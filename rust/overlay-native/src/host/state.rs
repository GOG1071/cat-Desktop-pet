//! Host state: the layer surface, its buffers, and the commands from stdin.

use super::gpu::GpuPath;
use crate::audio::Audio;
use crate::compose::{DamageRing, PixFmt};
use crate::engine::Engine;
use crate::protocol::{self, Cmd};
use calloop::{LoopHandle, RegistrationToken};
use cat_engine::{HostCmd, Rect};
use smithay_client_toolkit::{
    compositor::{CompositorState, Region},
    output::OutputState,
    reexports::client::{protocol::wl_output::WlOutput, Connection, QueueHandle},
    registry::RegistryState,
    seat::{pointer::ThemedPointer, SeatState},
    shell::{
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface},
        WaylandSurface,
    },
    shm::{
        slot::{Buffer, SlotPool},
        Shm,
    },
};
use std::io::Write;
use std::time::{Duration, Instant};

/// First `r` wait before mapping on the compositor's own choice of output (contract C1).
pub const R_TIMEOUT: Duration = Duration::from_secs(2);

pub struct Surf {
    pub layer: LayerSurface,
    /// Logical size from `configure`; `None` until the first configure.
    pub size: Option<(u32, u32)>,
    pub scale: i32,
}

pub struct Host {
    pub registry_state: RegistryState,
    pub output_state: OutputState,
    pub seat_state: SeatState,
    /// The seat's pointer (with its cursor), once the seat has one.
    pub pointer: Option<ThemedPointer>,
    /// Last pointer position on the surface (surface px), and the engine buttons pressed on it and not yet released.
    pub pointer_pos: (f64, f64),
    pub held_buttons: Vec<u8>,
    /// Top-left of the overlay in desktop px, from the last `b:` message: surface px + this = the desktop px of `d:`/`m:`/`u:`.
    pub origin: (i32, i32),
    pub compositor: CompositorState,
    pub layer_shell: LayerShell,
    pub shm: Shm,
    pub conn: Connection,
    /// GPU path wanted (not `CATPET_RENDERER=cpu`, not the stub engine) and not yet failed.
    pub want_gpu: bool,
    pub gpu: Option<GpuPath>,
    pub qh: QueueHandle<Host>,
    pub handle: LoopHandle<'static, Host>,
    pub engine: Box<dyn Engine>,
    pub audio: Option<Audio>,
    pub fmt: PixFmt,
    pub start: Instant,
    /// `CATPET_TEST_CLOCK`: the engine clock stands still at this many ms.
    pub frozen_ms: Option<f64>,
    /// `CATPET_TEST_REPLAY`: a frame-golden entry to replay into the engine before the first frame (test only).
    pub replay: Option<serde_json::Value>,

    pub surf: Option<Surf>,
    pub visible: bool,
    pub want_output: Option<(i32, i32, i32, i32)>,
    pub placed_output: Option<(i32, i32, i32, i32)>,
    pub yarn: Vec<(i32, i32, i32)>,
    pub max_fps: u32,
    pub exit: Option<i32>,
    pub ready_sent: bool,

    pub pool: Option<SlotPool>,
    pub bufs: Vec<Buffer>,
    pub ring: DamageRing,
    pub prev_dirty: Vec<Rect>,
    pub scratch: Vec<u8>,

    pub frame_pending: bool,
    pub last_draw: Option<Instant>,
    pub last_step: Option<Instant>,
    pub fallback_at: Option<Instant>,
    pub next_draw_at: Option<Instant>,
    pub fallback_timeouts: u32,
    pub last_remap: Option<Instant>,
    pub timer: Option<RegistrationToken>,
}

/// `CATPET_TEST_WINDOW=x,y,w,h` (output-local px): map a w x h window at x, y instead of covering the output. Test only,
/// never set by the main app; logged when used.
fn test_window() -> Option<(i32, i32, u32, u32)> {
    let v = std::env::var("CATPET_TEST_WINDOW").ok()?;
    let n: Vec<i64> = v.split(',').filter_map(|t| t.trim().parse().ok()).collect();
    match n[..] {
        [x, y, w, h] if w > 0 && h > 0 => {
            log(&format!("overlay: CATPET_TEST_WINDOW={v} (test only)"));
            Some((x as i32, y as i32, w as u32, h as u32))
        }
        _ => {
            log("overlay: CATPET_TEST_WINDOW is not x,y,w,h, ignored");
            None
        }
    }
}

pub fn send(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", line.replace('\n', " "));
    let _ = out.flush();
}

pub fn log(msg: &str) {
    send(&protocol::log_line(msg));
}

impl Host {
    pub fn now_ms(&self) -> f64 {
        self.frozen_ms.unwrap_or_else(|| self.start.elapsed().as_secs_f64() * 1000.0)
    }

    pub fn handle_line(&mut self, line: &str) {
        match protocol::parse_line(line) {
            Ok(None) => {}
            Err(e) => log(&format!("overlay: {e}")),
            Ok(Some(cmd)) => self.handle(cmd),
        }
    }

    fn handle(&mut self, cmd: Cmd) {
        let now = self.now_ms();
        match cmd {
            Cmd::Fast(s) => {
                if let Some(origin) = protocol::bounds_origin(&s) {
                    self.origin = origin;
                }
                self.engine.apply(&HostCmd::Fast(s), now)
            }
            Cmd::Config { silent, config } => {
                if let Some(v) = config.get("maxFps").and_then(|x| x.as_u64()) {
                    if v == 0 || (10..=240).contains(&v) {
                        self.max_fps = v as u32;
                    }
                }
                self.engine.apply(&HostCmd::Config { silent, config }, now)
            }
            Cmd::Action { action, payload } => self.engine.apply(&HostCmd::Action { action, payload }, now),
            Cmd::Output { x, y, w, h } => {
                self.want_output = Some((x, y, w, h));
                self.place();
            }
            Cmd::Yarn(balls) => {
                self.yarn = balls;
                self.apply_input_region();
                if let Some(s) = &self.surf {
                    s.layer.commit();
                }
            }
            Cmd::Visible(v) => {
                self.visible = v;
                self.engine.apply(&HostCmd::Visible(v), now);
                if v {
                    self.place();
                } else {
                    self.destroy_surface();
                }
            }
            Cmd::Quit => self.exit = Some(0),
        }
    }

    pub(super) fn find_output(&self, g: (i32, i32, i32, i32)) -> Option<WlOutput> {
        self.output_state.outputs().find(|o| {
            self.output_state.info(o).is_some_and(|i| i.logical_position == Some((g.0, g.1)) && i.logical_size == Some((g.2, g.3)))
        })
    }

    /// Puts the surface on the wanted output (recreating it when it sits elsewhere). Called after `r`, `v 1`, and when
    /// outputs change, so an `r` that arrives before its output is known is retried.
    pub fn place(&mut self) {
        if !self.visible {
            return;
        }
        let Some(g) = self.want_output else { return };
        let Some(out) = self.find_output(g) else {
            log(&format!("overlay: no output at {} {} {} {}", g.0, g.1, g.2, g.3));
            return;
        };
        if self.surf.is_some() && self.placed_output == Some(g) {
            return;
        }
        self.create_surface(Some(out), Some(g));
    }

    /// 2 s after start with no `r`: let the compositor pick the output (it picks the focused one).
    pub fn place_default(&mut self) {
        if self.surf.is_none() && self.visible && self.want_output.is_none() {
            log("overlay: no r within 2 s, mapping on the compositor's choice of output");
            self.create_surface(None, None);
        }
    }

    pub fn create_surface(&mut self, output: Option<WlOutput>, geometry: Option<(i32, i32, i32, i32)>) {
        self.destroy_surface();
        let scale = output.as_ref().and_then(|o| self.output_state.info(o)).map_or(1, |i| i.scale_factor.max(1));
        let wl = self.compositor.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(&self.qh, wl, Layer::Overlay, Some("cat-cursor-pet"), output.as_ref());
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(0, 0);
        if let Some((x, y, w, h)) = test_window() {
            // test only: a small window instead of the whole output, so a live check never covers the screen
            layer.set_anchor(Anchor::TOP | Anchor::LEFT);
            layer.set_margin(y, 0, 0, x);
            layer.set_size(w, h);
        }
        let _ = layer.set_buffer_scale(scale as u32);
        self.surf = Some(Surf { layer, size: None, scale });
        self.placed_output = geometry;
        // Empty input region from the first commit on: the overlay is click-through unless a yarn ball is there.
        self.apply_input_region();
        if let Some(s) = &self.surf {
            s.layer.commit();
        }
    }

    pub fn destroy_surface(&mut self) {
        self.release_held_buttons();
        // The GPU path holds raw pointers to the wl_surface and the display: it goes first.
        self.gpu = None;
        self.surf = None;
        self.bufs.clear();
        self.pool = None;
        self.ring.reset(0, 0);
        self.prev_dirty.clear();
        self.frame_pending = false;
        self.fallback_at = None;
        self.next_draw_at = None;
        self.fallback_timeouts = 0;
    }

    pub fn apply_input_region(&mut self) {
        let Some(s) = &self.surf else { return };
        match Region::new(&self.compositor) {
            Ok(region) => {
                for (x, y, w, h) in protocol::yarn_strips(&self.yarn) {
                    region.add(x, y, w, h);
                }
                s.layer.set_input_region(Some(region.wl_region()));
            }
            Err(e) => log(&format!("overlay: cannot create input region: {e}")),
        }
    }
}
