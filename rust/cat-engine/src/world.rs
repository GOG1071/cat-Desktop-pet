//! The state of one overlay: its cats, yarn balls, ripples, toast and sound cues (behaviour lane, phase 3).
//! `World` never draws: `step` returns a sorted `Frame` that the host composes with `render::draw_item` (D9).

use crate::contract::{HostCmd, StepOut};

pub struct World {
    _seed: u64,
}

impl World {
    /// `seed` seeds the one PRNG (mulberry32) that replaces every `Math.random` of the JS, in JS call order.
    pub fn new(seed: u64) -> World {
        World { _seed: seed }
    }

    /// Applies one message from the main app at `now_ms` (the JS `performance.now()`).
    pub fn apply(&mut self, cmd: &HostCmd, now_ms: f64) {
        let _ = (cmd, now_ms);
        unimplemented!("behaviour lane, phase 3")
    }

    /// Advances by `dt` seconds (the JS caps it at 0.05) and returns what to draw and play.
    pub fn step(&mut self, dt: f64, now_ms: f64) -> StepOut {
        let _ = (dt, now_ms);
        unimplemented!("behaviour lane, phase 3")
    }
}
