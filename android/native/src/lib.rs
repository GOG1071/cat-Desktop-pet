//! Cat Cursor Pet engine for Android (contract A1-A4, A7). `Engine` is the JNI-free core (one `World`, the touch mapper,
//! the window records and the draw cache) so the host tests drive it directly; `jni_api` holds the A2 exports.
//!
//! Keys the crate reads from the create/config JSON besides the engine's own (A8 tuning, stripped before the engine
//! sees them): `renderScaleCap` and `followReleaseMs` (both required at create), `clickRipples` is forced off (A4),
//! `renderer` = `auto` | `canvas` | `gpu` | `cpu` (optional, default `auto` = `canvas`: Kotlin replays `Engine::record`;
//! `gpu` and `cpu` go through `nativeRender`, see `gpu`).

pub mod audio;
pub mod gpu;
pub mod jni_api;
pub mod logcat;
pub mod skip;
pub mod surface;
pub mod touch;
pub mod windows;

use cat_engine::world::Probe;
use cat_engine::{HostCmd, Item, World};
use serde_json::{json, Value};
use std::collections::HashMap;
use touch::{Mapper, Out};
use windows::Rec;

/// What the last `render` of a window drew, to answer "nothing changed".
struct Drawn {
    item: Item,
    left: i32,
    top: i32,
    surface: usize,
    /// `now_ms` of the step this was drawn in (idle states redraw at ~15 fps, see `skip`).
    at_ms: f64,
    /// Keeps the window's native object alive, so a new Surface can never reuse `surface` (the address) and look drawn.
    _hold: Box<dyn std::any::Any>,
}

pub struct Engine {
    world: World,
    mapper: Mapper,
    density: f64,
    scale_cap: f64,
    now_ms: f64,
    recs: Vec<Rec>,
    drawn: HashMap<i32, Drawn>,
    /// One scratch pixmap per window id (cat and yarn windows differ in size, so a shared one reallocates every frame).
    scratch: HashMap<i32, surface::Scratch>,
    /// The shared GPU device and the per-window swap chains (nothing exists until the first GPU frame).
    gpu: gpu::Gpu,
    renderer: gpu::Mode,
    /// Why the GPU path was given up (`auto` only); the CPU path draws until `renderer` is set again.
    gpu_off: Option<String>,
    /// The display list of the last `record`, reused every frame (Kotlin reads it with `display_list`).
    dl: cat_engine::render::dlist::DisplayList,
    /// (frames, seconds) of `record` since the last `canvas timing:` line.
    record_acc: (u32, f64),
}

/// What `Engine::record` did.
#[derive(Debug, PartialEq, Eq)]
pub enum Recorded {
    /// Nothing changed since the last frame of this window and surface: draw nothing.
    Same,
    /// The list (`Engine::display_list`) holds this many floats and is ready to replay.
    Wrote(usize),
    /// The caller's array is too small: it needs this many floats. Nothing was committed; record again with a bigger one.
    TooSmall(usize),
}

fn number(m: &serde_json::Map<String, Value>, key: &str) -> Result<Option<f64>, String> {
    match m.get(key) {
        None => Ok(None),
        Some(n) => n.as_f64().filter(|n| n.is_finite() && *n >= 0.0).map(Some).ok_or_else(|| format!("config.{key} must be a number >= 0")),
    }
}

fn renderer_of(m: &serde_json::Map<String, Value>) -> Result<Option<gpu::Mode>, String> {
    match m.get("renderer") {
        None => Ok(None),
        Some(v) => gpu::Mode::parse(v.as_str().ok_or("config.renderer must be a string")?).map(Some),
    }
}

fn check_screen(w_px: i32, h_px: i32, density: f32) -> Result<(), String> {
    if w_px <= 0 || h_px <= 0 || !(density.is_finite() && density > 0.0) {
        return Err(format!("bad screen {w_px}x{h_px} at density {density}"));
    }
    Ok(())
}

impl Engine {
    /// `World::new`, then `Resize`, `Fast("b:0,0,w,h")`, `Config{silent:true}` (A2 `nativeCreate`).
    pub fn new(seed: i64, config: Value, w_px: i32, h_px: i32, density: f32) -> Result<Engine, String> {
        check_screen(w_px, h_px, density)?;
        let obj = config.as_object().ok_or("config must be a JSON object")?;
        let follow_release = number(obj, "followReleaseMs")?.ok_or("config.followReleaseMs missing (tuning.json, A8)")?;
        let scale_cap = number(obj, "renderScaleCap")?.filter(|c| *c > 0.0).ok_or("config.renderScaleCap missing (tuning.json, A8)")?;
        let user_mode = obj.get("mode").and_then(Value::as_str).unwrap_or("roam").to_string();
        let mut e = Engine {
            world: World::new(seed as u64),
            mapper: Mapper::new(&user_mode, follow_release),
            density: density as f64,
            scale_cap,
            now_ms: 0.0,
            recs: Vec::new(),
            drawn: HashMap::new(),
            scratch: HashMap::new(),
            gpu: gpu::Gpu::default(),
            renderer: renderer_of(obj)?.unwrap_or(gpu::Mode::Auto),
            gpu_off: None,
            dl: cat_engine::render::dlist::DisplayList::new(),
            record_acc: (0, 0.0),
        };
        e.set_screen(w_px, h_px, density);
        e.config(config)?;
        Ok(e)
    }

    fn send(&mut self, cmd: HostCmd) {
        self.world.apply(&cmd, self.now_ms);
    }

    fn set_screen(&mut self, w_px: i32, h_px: i32, density: f32) {
        let d = density as f64;
        self.density = d;
        self.send(HostCmd::Resize { w: w_px as f64 / d, h: h_px as f64 / d, scale: d });
        self.send(HostCmd::Fast(format!("b:0,0,{w_px},{h_px}")));
        self.drawn.clear();
    }

    /// `HostCmd::Config{silent:true}` with the A6 keys; the crate's own keys are taken out first.
    pub fn config(&mut self, config: Value) -> Result<(), String> {
        let Value::Object(mut cfg) = config else { return Err("config must be a JSON object".into()) };
        if let Some(c) = number(&cfg, "renderScaleCap")? {
            if c <= 0.0 {
                return Err("config.renderScaleCap must be > 0".into());
            }
            self.scale_cap = c;
            self.drawn.clear();
        }
        cfg.remove("renderScaleCap");
        if let Some(ms) = number(&cfg, "followReleaseMs")? {
            self.mapper.set_follow_release_ms(ms);
        }
        cfg.remove("followReleaseMs");
        if let Some(mode) = renderer_of(&cfg)? {
            self.set_renderer(mode);
        }
        cfg.remove("renderer");
        cfg.insert("clickRipples".into(), json!(false));
        if let Some(m) = cfg.get("mode").and_then(Value::as_str) {
            self.mapper.set_user_mode(m);
            if self.mapper.overridden() {
                cfg.remove("mode"); // the finger still has the cat in follow; the release brings the new mode
            }
        }
        self.send(HostCmd::Config { silent: true, config: Value::Object(cfg) });
        Ok(())
    }

    fn set_renderer(&mut self, mode: gpu::Mode) {
        if mode == self.renderer {
            return;
        }
        logcat::info(&format!("renderer set to {mode:?}"));
        self.renderer = mode;
        self.gpu_off = None;
        if mode == gpu::Mode::Cpu {
            self.gpu.release(); // disconnects the windows from Vulkan so the CPU path can lock them
        }
        self.drawn.clear();
    }

    /// `true` while windows are drawn on the GPU: the mode allows it and it has not been given up.
    pub fn gpu_wanted(&self) -> bool {
        self.renderer == gpu::Mode::Gpu && self.gpu_off.is_none()
    }

    /// The GPU path failed with `reason`. `gpu` mode: the error goes on to Kotlin. Any other mode never starts the GPU; if it
    /// is asked anyway: log it, drop every GPU surface, and draw with the CPU path from now on.
    pub fn gpu_failed(&mut self, reason: String) -> Result<(), String> {
        if self.renderer == gpu::Mode::Gpu {
            return Err(format!("gpu renderer: {reason}"));
        }
        logcat::warn(&format!("gpu renderer unavailable, drawing with the CPU path: {reason}"));
        self.gpu.release();
        self.gpu_off = Some(reason);
        self.drawn.clear();
        Ok(())
    }

    pub fn resize(&mut self, w_px: i32, h_px: i32, density: f32) -> Result<(), String> {
        check_screen(w_px, h_px, density)?;
        self.set_screen(w_px, h_px, density);
        Ok(())
    }

    fn run(&mut self, outs: Vec<Out>) {
        for o in outs {
            let cmd = match o {
                Out::Fast(s) => HostCmd::Fast(s),
                Out::Action(a) => HostCmd::Action { action: a, payload: Value::Null },
                Out::Mode(m) => HostCmd::Config { silent: true, config: json!({ "mode": m }) },
            };
            self.send(cmd);
        }
    }

    pub fn touch(&mut self, kind: i32, x: f32, y: f32, target: i32, now_ms: f64) {
        self.now_ms = now_ms;
        let outs = self.mapper.touch(kind, target, x, y, now_ms);
        self.run(outs);
    }

    /// `{"action": name, "payload": value | null}` (desktop `a <json>`).
    pub fn action(&mut self, json: &str) -> Result<(), String> {
        let v: Value = serde_json::from_str(json).map_err(|e| format!("action json: {e}"))?;
        let action = v.get("action").and_then(Value::as_str).ok_or("action json has no \"action\" string")?.to_string();
        let payload = v.get("payload").cloned().unwrap_or(Value::Null);
        self.send(HostCmd::Action { action, payload });
        Ok(())
    }

    pub fn visible(&mut self, on: bool) {
        self.send(HostCmd::Visible(on));
    }

    /// One frame: the records of every window (read them with [`Engine::recs`]) and the audio wishes to forward.
    pub fn step(&mut self, dt_ms: f64, now_ms: f64) -> Result<cat_engine::AudioFrame, String> {
        self.now_ms = now_ms;
        let outs = self.mapper.tick(now_ms);
        self.run(outs);
        let out = self.world.step(dt_ms / 1000.0, now_ms);
        let probe = self.world.probe();
        self.recs = windows::records(out.frame, &probe, self.density, self.buffer_scale())?;
        let ids: Vec<i32> = self.recs.iter().map(|r| r.id).collect();
        self.gpu.retain(&ids);
        Ok(out.audio)
    }

    /// `min(density, renderScaleCap)` (A4).
    pub fn buffer_scale(&self) -> f64 {
        self.density.min(self.scale_cap)
    }

    /// Records window `id` as a display list (canvas path) unless nothing changed (`skip`, same rule as `render`). `surface`
    /// identifies the Surface (Kotlin bumps it for a new one). `capacity` is the length of Kotlin's float array; on
    /// `TooSmall` the window is not marked drawn, so the retry records it again.
    pub fn record(&mut self, id: i32, left: i32, top: i32, surface: usize, capacity: usize) -> Result<Recorded, String> {
        let mut dl = std::mem::take(&mut self.dl);
        let mut out = Recorded::Same;
        let mut took = 0.0;
        let r = self.render(id, left, top, surface, Box::new(()), |item, _, _, density, k| {
            let t0 = std::time::Instant::now();
            cat_engine::render::dlist::record_item(&mut dl, item, (left as f64 / density, top as f64 / density), k);
            took = t0.elapsed().as_secs_f64();
            let n = dl.data().len();
            out = if n > capacity { Recorded::TooSmall(n) } else { Recorded::Wrote(n) };
            Ok(n <= capacity)
        });
        self.dl = dl;
        r?;
        if matches!(out, Recorded::Wrote(_)) {
            let (n, s) = (self.record_acc.0 + 1, self.record_acc.1 + took);
            self.record_acc = if n < 240 {
                (n, s)
            } else {
                logcat::info(&format!("canvas timing: record {:.2}ms (avg of {n} frames, last list {} floats)", s * 1e3 / n as f64, self.dl.data().len()));
                (0, 0.0)
            };
        }
        Ok(out)
    }

    /// The list of the last `record` that returned `Wrote` or `TooSmall`.
    pub fn display_list(&self) -> &[f32] {
        self.dl.data()
    }

    pub fn recs(&self) -> &[Rec] {
        &self.recs
    }

    /// Draws window `id` through `present(item, scratch, density, buffer_scale)` unless it is what the same `surface`
    /// showed last time at the same place and would look the same (`skip`); `false` = nothing changed (or `present` returned
    /// `Ok(false)`: the compositor took no frame, which is tried again next time).
    pub fn render(
        &mut self,
        id: i32,
        left: i32,
        top: i32,
        surface: usize,
        hold: Box<dyn std::any::Any>,
        present: impl FnOnce(&Item, &mut surface::Scratch, &mut gpu::Gpu, f64, f64) -> Result<bool, String>,
    ) -> Result<bool, String> {
        let rec = self.recs.iter().find(|r| r.id == id).ok_or_else(|| format!("no window {id} in the last step"))?;
        if self.drawn.get(&id).is_some_and(|d| d.left == left && d.top == top && d.surface == surface && skip::looks_the_same(&d.item, &rec.item, self.density.min(self.scale_cap), self.now_ms - d.at_ms)) {
            return Ok(false);
        }
        let k = self.density.min(self.scale_cap);
        if !present(&rec.item, self.scratch.entry(id).or_default(), &mut self.gpu, self.density, k)? {
            return Ok(false);
        }
        self.drawn.insert(id, Drawn { item: rec.item.clone(), left, top, surface, at_ms: self.now_ms, _hold: hold });
        Ok(true)
    }

    /// Which path draws, for the probe line: `gpu <adapter>`, `cpu` or `cpu (gpu unavailable: <reason>)`.
    fn renderer_label(&self) -> String {
        match (&self.gpu_off, self.renderer, self.gpu.adapter()) {
            (Some(why), _, _) => format!("cpu (gpu unavailable: {why})"),
            (None, gpu::Mode::Cpu, _) => "cpu".into(),
            (None, gpu::Mode::Auto | gpu::Mode::Canvas, _) => "canvas".into(),
            (None, _, Some(a)) => format!("gpu {a}"),
            (None, _, None) => "gpu (not started yet)".into(),
        }
    }

    /// `World::probe()` as JSON, for the A5 `catpet: probe` log line.
    pub fn probe_json(&self) -> String {
        let k = self.buffer_scale();
        let rows: Vec<Value> = self
            .world
            .probe()
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut row = probe_row(p);
                // The px the cat is drawn with (windows.rs: cat scale x buffer scale), next to the buffer scale itself.
                if let Some(Item::Cat(_, o)) = self.recs.iter().find(|r| r.id == 2 * i as i32).map(|r| &r.item) {
                    row["px"] = json!(o.px);
                }
                row["k"] = json!(k);
                row["renderer"] = json!(self.renderer_label());
                row
            })
            .collect();
        Value::Array(rows).to_string()
    }
}

fn probe_row(p: &Probe) -> Value {
    json!({ "x": p.x, "y": p.y, "state": p.state, "hotspot": [p.hotspot.0, p.hotspot.1], "yarn": [p.yarn.0, p.yarn.1, p.yarn.2] })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Value {
        json!({"scale": 0.5, "mode": "roam", "renderScaleCap": 1.5, "followReleaseMs": 3000})
    }

    #[test]
    fn create_needs_the_tuning_keys_and_the_second_render_of_an_unchanged_window_is_false() {
        assert!(Engine::new(1, json!({"mode": "roam"}), 1080, 2400, 2.75).is_err(), "no silent default for tuning");
        let mut e = Engine::new(1, cfg(), 1080, 2400, 2.75).expect("create");
        let mut now = 1000.0;
        for _ in 0..5 {
            now += 33.0;
            e.step(33.0, now).expect("step");
        }
        assert_eq!(e.recs().len(), 2, "one cat window and one yarn window");
        let drew = |e: &mut Engine| e.render(0, 10, 20, 1, Box::new(()), |_, s, _, _, _| s.draw(8, 8, &Item::Ripple(cat_engine::RippleView { x: 0.0, y: 0.0, s: 1.0, t: 0.0 }), (0.0, 0.0), 1.0).map(|_| true)).unwrap();
        assert!(drew(&mut e), "first render draws");
        assert!(!drew(&mut e), "same item, place and surface: nothing changed");
        assert!(e.render(0, 11, 20, 1, Box::new(()), |_, _, _, _, _| Ok(true)).unwrap(), "moved window draws again");
        assert!(e.render(7, 0, 0, 1, Box::new(()), |_, _, _, _, _| Ok(true)).is_err(), "unknown window is an error");
    }

    #[test]
    fn renderer_key_picks_the_path_and_only_gpu_mode_starts_the_gpu() {
        let with = |r: &str| Engine::new(1, json!({"mode": "roam", "renderScaleCap": 1.5, "followReleaseMs": 3000, "renderer": r}), 1080, 2400, 2.75);
        assert!(with("vulkan").is_err(), "an unknown renderer is an error, not a default");
        assert!(!with("cpu").unwrap().gpu_wanted(), "cpu mode never starts the GPU");
        assert!(!with("auto").unwrap().gpu_wanted(), "auto is the hardware canvas, not the GPU path");
        assert!(!with("canvas").unwrap().gpu_wanted());
        let mut e = with("gpu").unwrap();
        assert!(e.gpu_wanted());
        assert!(e.gpu_failed("no Vulkan".into()).is_err(), "gpu mode has no fallback");
    }

    #[test]
    fn record_writes_a_list_then_says_same_and_a_too_small_array_does_not_mark_the_window_drawn() {
        let mut e = Engine::new(1, cfg(), 1080, 2400, 2.75).expect("create");
        let mut now = 1000.0;
        for _ in 0..5 {
            now += 33.0;
            e.step(33.0, now).expect("step");
        }
        let n = match e.record(0, 10, 20, 1, usize::MAX).unwrap() {
            Recorded::Wrote(n) => n,
            other => panic!("first record must write, got {other:?}"),
        };
        println!("cat display list: {n} floats ({} KiB)", n * 4 / 1024);
        assert_eq!(e.display_list().len(), n);
        assert_eq!(e.display_list()[0], cat_engine::render::dlist::VERSION);
        assert_eq!(e.record(0, 10, 20, 1, usize::MAX).unwrap(), Recorded::Same, "unchanged window: nothing to draw");
        assert_eq!(e.record(0, 11, 20, 1, 8).unwrap(), Recorded::TooSmall(n), "a small array is reported, not truncated");
        assert!(matches!(e.record(0, 11, 20, 1, n).unwrap(), Recorded::Wrote(_)), "the retry records again");
        assert!(e.record(7, 0, 0, 1, n).is_err(), "unknown window is an error");
    }
}
