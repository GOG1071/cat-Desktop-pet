//! Port of the sound engine in `www/pet-app.js:401-533`, as data: every WebAudio call becomes a field of the
//! `AudioFrame` the host plays. All sounds count as decoded (contract C2), so the random stream does not depend on
//! async decode. Playback stays in the host.

use super::rng::Rng;
use crate::contract::{AudioFrame, LoopState, OneShot};
use std::collections::HashMap;

const LOOPS: [&str; 3] = ["purr", "roll", "sleep"];

#[derive(Debug, Default)]
pub struct Sound {
    /// `audioCtx` exists (created by the first `init()` with sound on).
    ctx: bool,
    /// `cfg.sound` and `cfg.soundVolume`, mirrored by the World.
    pub on: bool,
    pub volume: f64,
    /// `voice()`: pitch of this cat's coat.
    pub voice: f64,
    active: [bool; 3],
    last: HashMap<&'static str, f64>,
    sleep_at: f64,
    fall: bool,
    turn: usize,
    one_shots: Vec<OneShot>,
    stops: Vec<String>,
    hush_pending: bool,
}

pub fn voice_of(coat: &str) -> f64 {
    match coat {
        "orange" => 0.88,
        "white" => 1.12,
        _ => 1.04,
    }
}

impl Sound {
    pub fn new(on: bool, volume: f64, coat: &str) -> Sound {
        Sound { on, volume, voice: voice_of(coat), sleep_at: -1e9, ..Sound::default() }
    }

    pub fn init(&mut self) {
        if !self.on {
            return;
        }
        self.ctx = true;
    }

    fn ready(&self) -> bool {
        self.on && self.ctx
    }

    fn play(&mut self, name: &'static str, rate: f64, vary: f64, gap: f64, group: &'static str, now_ms: f64, rng: &mut Rng) -> bool {
        if !self.ready() {
            return false;
        }
        let t = now_ms / 1000.0;
        let last = self.last.get(group).copied().unwrap_or(-9.0);
        if t - last < gap {
            return false;
        }
        self.last.insert(group, t);
        let r = rate * (1.0 + (rng.next() - 0.5) * vary);
        self.one_shots.push(OneShot { name: name.to_string(), rate: r, gain: 1.0, stop_on_change: false });
        true
    }

    fn loop_want(&mut self, i: usize, want: bool) {
        if want && !self.active[i] {
            if !self.ready() {
                return;
            }
            self.active[i] = true;
        } else if !want && self.active[i] {
            self.active[i] = false;
        }
    }

    /// Fade out every loop (0.05 s) and cut the fall sound.
    pub fn hush(&mut self) {
        let mut any = false;
        for a in self.active.iter_mut() {
            if *a {
                *a = false;
                any = true;
            }
        }
        if self.fall {
            self.stops.push("fall".to_string());
            self.fall = false;
            any = true;
        }
        if any {
            self.hush_pending = true;
        }
    }

    pub fn meow(&mut self, loud: f64, now_ms: f64, rng: &mut Rng) {
        self.init();
        let name: &'static str = if loud > 0.5 {
            self.turn = (self.turn + 1 + (rng.next() * 2.0).floor() as usize) % 4;
            ["meow1", "meow2", "meow3", "meow4"][self.turn]
        } else {
            ["mew1", "mew2"][(rng.next() * 2.0).floor() as usize]
        };
        let (gap, voice) = (if loud > 0.5 { 0.7 } else { 0.35 }, self.voice);
        self.play(name, voice, 0.1, gap, "meow", now_ms, rng);
    }

    pub fn paw(&mut self, both: bool, now_ms: f64, rng: &mut Rng) {
        self.init();
        self.play(if both { "pats" } else { "pat" }, 1.0, 0.16, 0.04, if both { "pats" } else { "pat" }, now_ms, rng);
    }

    pub fn change(&mut self, s: &str, prev: &str, now_ms: f64, rng: &mut Rng) {
        self.init();
        if s == "stretch" {
            self.play("rub", 1.0, 0.1, 0.04, "rub", now_ms, rng);
        } else if prev == "stretch" && s != "spinFall" {
            self.play("drop", 1.0, 0.1, 0.04, "drop", now_ms, rng);
        }
        if s == "spinFall" {
            self.fall = self.play("fall", 1.0, 0.0, 0.04, "fall", now_ms, rng);
        } else if prev == "spinFall" {
            self.fall = false;
        }
        if s == "sleep" {
            self.sleep_at = now_ms;
        }
    }

    /// Per frame: every cat's current state; a loop plays while any cat is in its state.
    pub fn frame(&mut self, states: &[&str], now_ms: f64) {
        if !self.ctx || !self.on {
            self.hush();
            return;
        }
        let any = |n: &str| states.contains(&n);
        self.loop_want(0, any("purr360"));
        self.loop_want(1, any("roll"));
        let sleeping = any("sleep") && now_ms - self.sleep_at < 14000.0;
        self.loop_want(2, sleeping);
    }

    /// What the host does this frame; clears the one-shots and stops queued since the last call.
    pub fn take(&mut self) -> AudioFrame {
        let v = self.voice;
        let params: [(f64, f64, f64, f64); 3] = [(v, 1.0, 0.35, 0.6), (1.0, 1.0, 0.08, 0.12), (v, 1.0, 1.2, 1.6)];
        let loops = (0..3)
            .map(|i| LoopState { name: LOOPS[i].to_string(), on: self.active[i], rate: params[i].0, gain: params[i].1, fade_in_s: params[i].2, fade_out_s: params[i].3 })
            .collect();
        AudioFrame {
            enabled: self.on,
            master_gain: self.volume,
            loops,
            one_shots: std::mem::take(&mut self.one_shots),
            stop_one_shots: std::mem::take(&mut self.stops),
            hush: std::mem::take(&mut self.hush_pending),
        }
    }
}
