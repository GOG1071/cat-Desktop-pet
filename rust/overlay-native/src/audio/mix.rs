//! The sample mixer: voices with the envelopes of `pet-app.js:401-533`, driven by one `AudioFrame` per frame (C2).
//! Pure DSP, no device: `audio_test.rs` renders it directly.

use super::decode::{Pcm, Sounds};
use cat_engine::AudioFrame;
use std::collections::HashMap;
use std::sync::Arc;

const MAX_VOICES: usize = 32;
const HUSH_FADE_S: f64 = 0.05;
/// WebAudio's `setValueAtTime(0.0001)` starting gain of a loop.
const LOOP_FLOOR: f32 = 0.0001;

#[derive(Debug, Clone, Copy)]
pub enum Ramp {
    Hold,
    /// Linear to `target`, `step` per output frame.
    Up { target: f32, step: f32 },
    /// `setTargetAtTime(0, t, tau)`: multiply by `k` per frame; stop after `left` frames (2 * fade_out_s).
    Down { k: f32, left: u64 },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Loop(String),
    OneShot(String, bool),
}

pub struct Voice {
    pub kind: Kind,
    pcm: Arc<Pcm>,
    pub pos: f64,
    step: f64,
    loop_range: Option<(f64, f64)>,
    pub gain: f32,
    pub ramp: Ramp,
    pub dead: bool,
    /// A fading-out loop is no longer "active" (the JS deletes it from `loops` at once).
    pub active: bool,
}

pub struct Mixer {
    out_rate: u32,
    sounds: Sounds,
    pub master: f32,
    pub voices: Vec<Voice>,
}

impl Mixer {
    pub fn new(sounds: Sounds, out_rate: u32) -> Mixer {
        Mixer { out_rate, sounds, master: 1.0, voices: Vec::new() }
    }

    fn voice(&self, name: &str, rate: f64, gain: f32, kind: Kind, loop_pts: Option<(f64, f64)>) -> Option<Voice> {
        let pcm = self.sounds.pcm.get(name)?.clone();
        let src = pcm.rate as f64;
        let range = loop_pts.map(|(a, len)| (a * src, (a + len) * src));
        Some(Voice {
            kind,
            pos: range.map_or(0.0, |r| r.0.round()),
            step: rate * src / self.out_rate as f64,
            loop_range: range.map(|(a, b)| (a.round(), b.round())),
            pcm,
            gain,
            ramp: Ramp::Hold,
            dead: false,
            active: true,
        })
    }

    fn off(&mut self, i: usize, fade_out_s: f64) {
        let v = &mut self.voices[i];
        v.active = false;
        let tau = (fade_out_s / 3.0).max(1e-4) * self.out_rate as f64;
        v.ramp = Ramp::Down { k: (-1.0 / tau).exp() as f32, left: (2.0 * fade_out_s * self.out_rate as f64) as u64 };
    }

    fn loop_index(&self, name: &str) -> Option<usize> {
        self.voices.iter().position(|v| v.active && v.kind == Kind::Loop(name.to_string()))
    }

    /// One frame of wishes. Loops already on keep their start parameters, like the JS `loop()`.
    pub fn apply(&mut self, a: &AudioFrame) {
        self.master = a.master_gain as f32;
        let hush = a.hush || !a.enabled;
        if hush {
            for i in 0..self.voices.len() {
                if self.voices[i].active && matches!(self.voices[i].kind, Kind::Loop(_)) {
                    self.off(i, HUSH_FADE_S);
                }
            }
            for v in &mut self.voices {
                if matches!(v.kind, Kind::OneShot(_, true)) {
                    v.dead = true;
                }
            }
        }
        if !a.enabled {
            return;
        }
        for l in &a.loops {
            match (l.on, self.loop_index(&l.name)) {
                (true, None) if !hush => {
                    let pts = self.sounds.loops.get(&l.name).copied();
                    if let Some(mut v) = self.voice(&l.name, l.rate, 0.0, Kind::Loop(l.name.clone()), pts) {
                        let steps = (l.fade_in_s * self.out_rate as f64).max(1.0);
                        v.gain = LOOP_FLOOR;
                        v.ramp = Ramp::Up { target: l.gain as f32, step: ((l.gain as f32 - LOOP_FLOOR) / steps as f32).max(0.0) };
                        self.push(v);
                    }
                }
                (false, Some(i)) => self.off(i, l.fade_out_s),
                _ => {}
            }
        }
        for n in &a.stop_one_shots {
            for v in &mut self.voices {
                if matches!(&v.kind, Kind::OneShot(k, _) if k == n) {
                    v.dead = true;
                }
            }
        }
        for s in &a.one_shots {
            if let Some(v) = self.voice(&s.name, s.rate, s.gain as f32, Kind::OneShot(s.name.clone(), s.stop_on_change), None) {
                self.push(v);
            }
        }
    }

    fn push(&mut self, v: Voice) {
        if self.voices.len() >= MAX_VOICES {
            self.voices.remove(0);
        }
        self.voices.push(v);
    }

    /// Mixes stereo interleaved frames into `out` (overwritten).
    pub fn render(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        for v in &mut self.voices {
            for frame in out.chunks_exact_mut(2) {
                if v.dead {
                    break;
                }
                let (l, r) = v.sample();
                frame[0] += l * v.gain * self.master;
                frame[1] += r * v.gain * self.master;
                v.advance();
            }
        }
        self.voices.retain(|v| !v.dead);
        for s in out.iter_mut() {
            *s = s.clamp(-1.0, 1.0);
        }
    }
}

impl Voice {
    fn at(&self, i: usize) -> (f32, f32) {
        let c = self.pcm.channels as usize;
        let d = &self.pcm.data;
        let l = d.get(i * c).copied().unwrap_or(0.0);
        (l, if c > 1 { d.get(i * c + 1).copied().unwrap_or(0.0) } else { l })
    }

    /// Linear interpolation; the sample after the loop end is the loop start, so the seam has no gap.
    fn sample(&self) -> (f32, f32) {
        let i = self.pos.floor() as usize;
        let f = (self.pos - self.pos.floor()) as f32;
        let mut j = i + 1;
        if let Some((a, b)) = self.loop_range {
            if j as f64 >= b {
                j = a as usize + (j - b as usize);
            }
        }
        let (a, b) = (self.at(i), self.at(j));
        (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
    }

    fn advance(&mut self) {
        self.pos += self.step;
        match self.loop_range {
            Some((a, b)) if self.pos >= b => self.pos = a + (self.pos - b),
            None if self.pos >= self.pcm.frames() as f64 => self.dead = true,
            _ => {}
        }
        match &mut self.ramp {
            Ramp::Hold => {}
            Ramp::Up { target, step } => {
                self.gain = (self.gain + *step).min(*target);
                if self.gain >= *target {
                    self.ramp = Ramp::Hold;
                }
            }
            Ramp::Down { k, left } => {
                self.gain *= *k;
                *left = left.saturating_sub(1);
                if *left == 0 {
                    self.dead = true;
                }
            }
        }
    }
}

/// Name lookup helper for tests.
pub fn names(m: &Mixer) -> HashMap<String, usize> {
    let mut h = HashMap::new();
    for v in &m.voices {
        let n = match &v.kind {
            Kind::Loop(n) | Kind::OneShot(n, _) => n.clone(),
        };
        *h.entry(n).or_insert(0) += 1;
    }
    h
}
