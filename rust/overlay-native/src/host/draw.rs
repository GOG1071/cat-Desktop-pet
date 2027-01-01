//! Frame pacing, the draw path, and the stall watchdog (contract N2, plan phase 4).
//!
//! Draw on `frame` callbacks capped by `maxFps`. A timer commits anyway when no callback arrives within
//! max(3 frame intervals, 500 ms); the `watch_frames` remap of overlay-gtk4 fires only after 3 consecutive such
//! timeouts while visible, with a 30 s cooldown, so a low maxFps never triggers it.

use super::gpu::GpuPath;
use super::state::{log, send, Host};
use crate::compose::{frame_damage, merge, pick, render_rects, Pick};
use crate::engine::draw_frame;
use crate::protocol::READY_LINE;
use calloop::timer::{TimeoutAction, Timer};
use cat_engine::HostCmd;
use smithay_client_toolkit::{
    compositor::FrameCallbackData,
    shell::WaylandSurface,
    shm::slot::SlotPool,
};
use std::time::{Duration, Instant};

const MAX_BUFFERS: usize = 3;
const FALLBACK_FLOOR: Duration = Duration::from_millis(500);
const REMAP_AFTER_TIMEOUTS: u32 = 3;
const REMAP_COOLDOWN: Duration = Duration::from_secs(30);
const NO_BUFFER_RETRY: Duration = Duration::from_millis(4);

impl Host {
    fn interval(&self) -> Duration {
        if self.max_fps == 0 { Duration::ZERO } else { Duration::from_secs_f64(1.0 / self.max_fps as f64) }
    }

    fn fallback_after(&self) -> Duration {
        (self.interval() * 3).max(FALLBACK_FLOOR)
    }

    /// The surface got a size or scale: tell the engine, drop the buffers and draw a full first frame.
    pub fn reconfigured(&mut self) {
        let Some(s) = &self.surf else { return };
        let Some((w, h)) = s.size else { return };
        let scale = s.scale;
        let (bw, bh) = (w * scale as u32, h * scale as u32);
        if self.gpu.is_none() && self.want_gpu && self.try_gpu(bw, bh) {
            return; // the surface was recreated for the CPU path; its configure calls this again
        }
        if let Some(g) = self.gpu.as_mut() {
            g.resize(bw, bh);
        }
        self.bufs.clear();
        self.pool = None;
        self.prev_dirty.clear();
        self.ring.reset(w as i32 * scale, h as i32 * scale);
        let now = self.now_ms();
        self.engine.apply(&HostCmd::Resize { w: w as f64, h: h as f64, scale: scale as f64 }, now);
        self.draw();
    }

    /// Sets up the GPU path on the current surface. Returns `true` when that failed and the surface was recreated (a wgpu
    /// surface may have claimed the old wl_surface, so the CPU path gets a fresh one); the failure is logged and final.
    fn try_gpu(&mut self, bw: u32, bh: u32) -> bool {
        let Some(s) = &self.surf else { return false };
        match GpuPath::new(&self.conn, s.layer.wl_surface(), bw, bh) {
            Ok(g) => {
                log(&format!("overlay: GPU renderer (vello on wgpu): {}", g.adapter));
                self.gpu = Some(g);
                false
            }
            Err(e) => {
                self.gpu_lost(&format!("GPU renderer unavailable: {e}"));
                true
            }
        }
    }

    /// The GPU path failed for good: say so, and map a fresh surface for the tiny-skia + wl_shm path.
    fn gpu_lost(&mut self, why: &str) {
        log(&format!("overlay: {why}; using the CPU renderer (tiny-skia + wl_shm)"));
        self.want_gpu = false;
        let output = self.want_output.and_then(|g| self.find_output(g));
        let geometry = self.placed_output;
        self.create_surface(output, geometry);
    }

    /// Steps the world for one frame (the clock, audio and the yarn message): shared by both draw paths.
    fn step_world(&mut self, now: Instant) -> (cat_engine::StepOut, f64) {
        if let Some(entry) = self.replay.take() {
            super::replay::run(&mut *self.engine, &entry);
        }
        // frozen: World::step returns an EMPTY frame for dt <= 0, so a frozen clock steps by a nanosecond instead (a still frame, not a blank one)
        let dt = if self.frozen_ms.is_some() { 1e-9 } else { self.last_step.map_or(0.0, |t| now.duration_since(t).as_secs_f64()) };
        self.last_step = Some(now);
        let now_ms = self.now_ms();
        let out = self.engine.step(dt, now_ms);
        if let Some(Err(e)) = self.audio.as_mut().map(|a| a.apply(&out.audio)) {
            log(&format!("overlay: {e}; running without sound"));
        }
        if let Some(m) = &out.yarn_msg {
            send(&m.to_string());
        }
        // Story events (pickup, act): one line each, after the yarn message.
        for line in &out.story_out {
            send(&line.to_string());
        }
        (out, now_ms)
    }

    /// One GPU frame: take a swap-chain image (blocks to the compositor's pace), step, record, render, present. The whole
    /// surface is redrawn every frame (a Vulkan surface has no `wl_shm` damage); the next frame is timed by `max_fps`.
    fn draw_gpu(&mut self) {
        let Some((w, h, scale)) = self.surf.as_ref().and_then(|s| s.size.map(|(w, h)| (w, h, s.scale))) else { return };
        let now = Instant::now();
        let got = self.gpu.as_mut().map(|g| g.acquire());
        match got {
            Some(Ok(true)) => {}
            Some(Ok(false)) => {
                self.next_draw_at = Some(now + NO_BUFFER_RETRY * 4);
                self.rearm();
                return;
            }
            Some(Err(e)) => return self.gpu_lost(&e),
            None => return,
        }
        let (out, now_ms) = self.step_world(now);
        let Some(g) = self.gpu.as_mut() else { return };
        if let Err(e) = g.draw(&out.frame, now_ms, (w as f64, h as f64), scale as f64) {
            return self.gpu_lost(&e);
        }
        self.last_draw = Some(now);
        self.next_draw_at = Some(now + self.interval());
        self.rearm();
        if !self.ready_sent {
            self.ready_sent = true;
            send(READY_LINE);
        }
    }

    /// A free buffer of the pool, allocating lazily (2 in practice, a third when both are held); `None` = skip the frame.
    fn pick_buffer(&mut self, bw: i32, bh: i32) -> Option<usize> {
        if self.pool.is_none() {
            match SlotPool::new((bw * bh * 4) as usize, &self.shm) {
                Ok(p) => self.pool = Some(p),
                Err(e) => {
                    log(&format!("overlay: cannot create shm pool: {e}"));
                    return None;
                }
            }
        }
        let pool = self.pool.as_mut()?;
        let held: Vec<bool> = self.bufs.iter().map(|b| b.canvas(pool).is_none()).collect();
        match pick(&held, MAX_BUFFERS) {
            Pick::Use(i) => return Some(i),
            Pick::Skip => return None,
            Pick::Alloc => {}
        }
        match pool.create_buffer(bw, bh, bw * 4, self.fmt.wl()) {
            Ok((b, _)) => {
                self.bufs.push(b);
                self.ring.add_buffer();
                Some(self.bufs.len() - 1)
            }
            Err(e) => {
                log(&format!("overlay: cannot create shm buffer: {e}"));
                None
            }
        }
    }

    /// Steps the world and draws one frame into a free buffer, then commits it.
    pub fn draw(&mut self) {
        if self.gpu.is_some() {
            return self.draw_gpu();
        }
        let Some(s) = &self.surf else { return };
        let Some((w, h)) = s.size else { return };
        let scale = s.scale;
        let (bw, bh) = (w as i32 * scale, h as i32 * scale);
        let Some(idx) = self.pick_buffer(bw, bh) else {
            // All buffers held (or no memory): nothing was stepped, so no damage is lost. Try again shortly.
            self.next_draw_at = Some(Instant::now() + NO_BUFFER_RETRY);
            self.rearm();
            return;
        };
        let now = Instant::now();
        let (out, now_ms) = self.step_world(now);
        let damage = frame_damage(&out.frame.dirty, &mut self.prev_dirty, scale as f64, bw, bh);
        self.ring.push(&damage);
        let rects = merge(self.ring.take(idx));
        let (Some(pool), Some(surf)) = (self.pool.as_mut(), self.surf.as_ref()) else { return };
        let buf = &self.bufs[idx];
        let Some(canvas) = buf.canvas(pool) else { return };
        let engine = &*self.engine;
        let frame = &out.frame;
        render_rects(canvas, (bw * 4) as usize, self.fmt, &rects, scale as f64, &mut self.scratch, &mut |pm, origin, dpr| {
            draw_frame(engine, pm, frame, now_ms, (w as f64, h as f64), origin, dpr)
        });
        let wl = surf.layer.wl_surface();
        for r in &rects {
            wl.damage_buffer(r.x0, r.y0, r.w(), r.h());
        }
        if buf.attach_to(wl).is_err() {
            log("overlay: buffer was still active at attach");
        }
        wl.frame(&self.qh, FrameCallbackData(wl.clone()));
        surf.layer.commit();
        self.last_draw = Some(now);
        self.frame_pending = true;
        self.fallback_at = Some(now + self.fallback_after());
        self.rearm();
        if !self.ready_sent {
            self.ready_sent = true;
            send(READY_LINE);
        }
    }

    /// A `frame` callback: draw now, or at the fps cap.
    pub fn on_frame_callback(&mut self) {
        self.frame_pending = false;
        self.fallback_timeouts = 0;
        self.fallback_at = None;
        let earliest = self.last_draw.map_or_else(Instant::now, |t| t + self.interval());
        if Instant::now() + Duration::from_millis(1) >= earliest {
            self.draw();
        } else {
            self.next_draw_at = Some(earliest);
            self.rearm();
        }
    }

    /// One calloop timer for the nearest of: the capped-fps draw, the no-buffer retry, the fallback commit.
    pub fn rearm(&mut self) {
        if let Some(t) = self.timer.take() {
            self.handle.remove(t);
        }
        let Some(at) = [self.next_draw_at, self.fallback_at].into_iter().flatten().min() else { return };
        let token = self.handle.insert_source(Timer::from_deadline(at), |_, _, host| {
            host.timer = None;
            host.on_timer();
            TimeoutAction::Drop
        });
        match token {
            Ok(t) => self.timer = Some(t),
            Err(e) => log(&format!("overlay: cannot arm timer: {e}")),
        }
    }

    fn on_timer(&mut self) {
        let now = Instant::now();
        if self.next_draw_at.is_some_and(|t| t <= now) {
            self.next_draw_at = None;
            self.draw();
        }
        if self.frame_pending && self.fallback_at.is_some_and(|t| t <= now) {
            self.fallback_timeouts += 1;
            self.fallback_at = None;
            if self.fallback_timeouts >= REMAP_AFTER_TIMEOUTS && self.visible && self.cooled_down(now) {
                self.remap(now);
            } else {
                self.draw();
            }
        }
        self.rearm();
    }

    fn cooled_down(&self, now: Instant) -> bool {
        self.last_remap.is_none_or(|t| now.duration_since(t) >= REMAP_COOLDOWN)
    }

    fn remap(&mut self, now: Instant) {
        log(&format!("overlay: no frame callback for {} fallback timeouts, remapping", self.fallback_timeouts));
        self.last_remap = Some(now);
        self.fallback_timeouts = 0;
        let output = self.want_output.and_then(|g| self.output_state.outputs().find(|o| {
            self.output_state.info(o).is_some_and(|i| i.logical_position == Some((g.0, g.1)) && i.logical_size == Some((g.2, g.3)))
        }));
        let geometry = self.placed_output;
        self.create_surface(output, geometry);
    }
}
