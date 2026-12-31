//! Cat Cursor Pet engine for Android (contract A1-A4, A7). `Engine` is the JNI-free core (one `World`, the touch mapper,
//! the window records and the draw cache) so the host tests drive it directly; `jni_api` holds the A2 exports.
//!
//! Keys the crate reads from the create/config JSON besides the engine's own (A8 tuning, stripped before the engine
//! sees them): `renderScaleCap` and `followReleaseMs` (both required at create), `clickRipples` is forced off (A4).

pub mod audio;
pub mod jni_api;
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
}

fn number(m: &serde_json::Map<String, Value>, key: &str) -> Result<Option<f64>, String> {
    match m.get(key) {
        None => Ok(None),
        Some(n) => n.as_f64().filter(|n| n.is_finite() && *n >= 0.0).map(Some).ok_or_else(|| format!("config.{key} must be a number >= 0")),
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
        Ok(out.audio)
    }

    /// `min(density, renderScaleCap)` (A4).
    pub fn buffer_scale(&self) -> f64 {
        self.density.min(self.scale_cap)
    }

    pub fn recs(&self) -> &[Rec] {
        &self.recs
    }

    /// Draws window `id` through `present(item, scratch, density, buffer_scale)` unless it is what the same `surface`
    /// showed last time at the same place and would look the same (`skip`); `false` = nothing changed.
    pub fn render(
        &mut self,
        id: i32,
        left: i32,
        top: i32,
        surface: usize,
        hold: Box<dyn std::any::Any>,
        present: impl FnOnce(&Item, &mut surface::Scratch, f64, f64) -> Result<(), String>,
    ) -> Result<bool, String> {
        let rec = self.recs.iter().find(|r| r.id == id).ok_or_else(|| format!("no window {id} in the last step"))?;
        if self.drawn.get(&id).is_some_and(|d| d.left == left && d.top == top && d.surface == surface && skip::looks_the_same(&d.item, &rec.item, self.density.min(self.scale_cap), self.now_ms - d.at_ms)) {
            return Ok(false);
        }
        let k = self.density.min(self.scale_cap);
        present(&rec.item, self.scratch.entry(id).or_default(), self.density, k)?;
        self.drawn.insert(id, Drawn { item: rec.item.clone(), left, top, surface, at_ms: self.now_ms, _hold: hold });
        Ok(true)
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
        let drew = |e: &mut Engine| e.render(0, 10, 20, 1, Box::new(()), |_, s, _, _| s.draw(8, 8, &Item::Ripple(cat_engine::RippleView { x: 0.0, y: 0.0, s: 1.0, t: 0.0 }), (0.0, 0.0), 1.0).map(|_| ())).unwrap();
        assert!(drew(&mut e), "first render draws");
        assert!(!drew(&mut e), "same item, place and surface: nothing changed");
        assert!(e.render(0, 11, 20, 1, Box::new(()), |_, _, _, _| Ok(())).unwrap(), "moved window draws again");
        assert!(e.render(7, 0, 0, 1, Box::new(()), |_, _, _, _| Ok(())).is_err(), "unknown window is an error");
    }
}
