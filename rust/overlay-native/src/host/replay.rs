//! Test seam `CATPET_TEST_REPLAY=<manifest.json>#<entry file>` (phase 6, visual check). Read once, logged when set, never
//! set by the main app. Before the first frame the host replays the recorded inputs of one `kind: frame` golden entry
//! (`rust/cat-engine/tests/golden/manifest.json`) into the engine at 60 Hz, exactly as `cat-engine/tests/behaviour_trace.rs`
//! does, then holds there: with `CATPET_TEST_CLOCK=<ms>:<seed>` every later step has dt = 0. For the frame goldens use
//! `CATPET_TEST_CLOCK=6000:1` (page clock = `start_ms` 1000 + 5 s).

use super::state::log;
use crate::engine::Engine;
use cat_engine::HostCmd;
use serde_json::Value;

const FRAME_MS: f64 = 1000.0 / 60.0;

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

/// The golden entry named by `CATPET_TEST_REPLAY`, or `None` when unset. A bad value is logged and ignored.
pub fn from_env() -> Option<Value> {
    let spec = std::env::var("CATPET_TEST_REPLAY").ok()?;
    log(&format!("overlay: CATPET_TEST_REPLAY={spec} (test only)"));
    let load = || -> Result<Value, String> {
        let (path, file) = spec.rsplit_once('#').ok_or("not <manifest.json>#<entry file>")?;
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let manifest: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        manifest["entries"]
            .as_array()
            .and_then(|es| es.iter().find(|e| e["file"].as_str() == Some(file)))
            .cloned()
            .ok_or_else(|| format!("no entry {file} in {path}"))
    };
    match load() {
        Ok(v) => Some(v),
        Err(e) => {
            log(&format!("overlay: CATPET_TEST_REPLAY ignored: {e}"));
            None
        }
    }
}

/// Feeds the entry's inputs and steps the engine for `frames` frames (the loop of `behaviour_trace.rs::replay`).
pub fn run(engine: &mut dyn Engine, entry: &Value) {
    let start = num(&entry["start_ms"]);
    let frames = entry["frames"].as_u64().unwrap_or(0) as usize;
    let inputs = entry["inputs"].as_array().cloned().unwrap_or_default();
    let mut max_fps = num(&entry["config0"]["maxFps"]);
    let mut next_in = 0;
    let mut prev_ts: Option<f64> = None;
    let mut tick_at = Some(start + FRAME_MS);
    for frame in 0..frames {
        let now_in = start + frame as f64 * FRAME_MS;
        while next_in < inputs.len() && inputs[next_in]["f"].as_u64() == Some(frame as u64) {
            let i = &inputs[next_in];
            next_in += 1;
            let cmd = match i["k"].as_str() {
                Some("fast") => HostCmd::Fast(i["s"].as_str().unwrap_or_default().to_string()),
                Some("config") => {
                    if let Some(m) = i["config"]["maxFps"].as_f64() {
                        max_fps = m;
                    }
                    HostCmd::Config { silent: i["silent"].as_bool().unwrap_or(true), config: i["config"].clone() }
                }
                Some("action") => HostCmd::Action { action: i["action"].as_str().unwrap_or_default().to_string(), payload: i["payload"].clone() },
                Some("resize") => HostCmd::Resize { w: num(&i["w"]), h: num(&i["h"]), scale: num(&i["dpr"]) },
                other => {
                    log(&format!("overlay: replay: unknown input kind {other:?}, skipped"));
                    continue;
                }
            };
            engine.apply(&cmd, now_in);
        }
        let now = start + (frame + 1) as f64 * FRAME_MS;
        if tick_at.is_some_and(|d| d <= now + 1e-9) {
            let dt = ((now - prev_ts.unwrap_or(now - 16.0)) / 1000.0).min(0.05);
            prev_ts = Some(now);
            tick_at = if max_fps > 0.0 { Some(now + (1000.0 / max_fps - 6.0).max(0.0)) } else { Some(now + 1e-6) };
            if dt > 0.0 {
                engine.step(dt, now);
            }
        }
    }
    log(&format!("overlay: replayed {frames} frames of {}", entry["file"].as_str().unwrap_or("?")));
}
