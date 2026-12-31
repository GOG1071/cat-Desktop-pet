//! Port of `www/engine/clips.js`: every clip maps t in 0..1 to a full pose. Pure functions of t, no randomness.

use super::chan::*;
use std::f64::consts::PI;
use std::sync::OnceLock;

// ---------------------------------------------------------------- small maths (arguments in cycles for sn / cs)
fn sn(x: f64) -> f64 {
    (x * TAU).sin()
}
fn cs(x: f64) -> f64 {
    (x * TAU).cos()
}
fn bump(t: f64, c: f64, w: f64) -> f64 {
    let d = (t - c).abs() / w;
    if d >= 1.0 { 0.0 } else { (1.0 + (d * PI).cos()) / 2.0 }
}
fn win(t: f64, a: f64, b: f64, f: f64) -> f64 {
    ss(a, a + f, t) * (1.0 - ss(b - f, b, t))
}

// ---------------------------------------------------------------- pose sequence (monotone cubic per channel)
struct Track {
    v: Vec<f64>,
    mi: Vec<f64>,
    mo: Vec<f64>,
}
pub struct Seq {
    t: Vec<f64>,
    tracks: Vec<Track>,
    lag: [f64; 16],
}

/// A key: time, pose, `hit` (arrive accelerating and stop dead).
type Key = (f64, Flat, bool);

impl Seq {
    fn new(keys: &[Key], lag: &[(usize, f64)]) -> Seq {
        let n = keys.len();
        let t: Vec<f64> = keys.iter().map(|k| k.0).collect();
        let mut tracks = Vec::with_capacity(N);
        for c in 0..N {
            let v: Vec<f64> = keys.iter().map(|k| k.1[c]).collect();
            let mut d = Vec::new();
            let (mut mi, mut mo) = (vec![0.0; n], vec![0.0; n]);
            for i in 0..n - 1 {
                d.push((v[i + 1] - v[i]) / (t[i + 1] - t[i]));
            }
            for i in 1..n - 1 {
                if keys[i].2 {
                    mi[i] = 2.0 * d[i - 1];
                    mo[i] = 0.0;
                    continue;
                }
                if d[i - 1] * d[i] > 0.0 {
                    let (h0, h1) = (t[i] - t[i - 1], t[i + 1] - t[i]);
                    let (w1, w2) = (2.0 * h1 + h0, h1 + 2.0 * h0);
                    let m = (w1 + w2) / (w1 / d[i - 1] + w2 / d[i]);
                    mi[i] = m;
                    mo[i] = m;
                }
            }
            tracks.push(Track { v, mi, mo });
        }
        let mut l = [0.0; 16];
        for &(g, x) in lag {
            l[g] = x;
        }
        Seq { t, tracks, lag: l }
    }

    fn at_track(&self, tr: &Track, t: f64) -> f64 {
        let n = self.t.len();
        let mut i = 0;
        while i + 2 < n && t >= self.t[i + 1] {
            i += 1;
        }
        let h = self.t[i + 1] - self.t[i];
        let u = clamp01((t - self.t[i]) / h);
        let (u2, u3) = (u * u, u * u * u);
        (2.0 * u3 - 3.0 * u2 + 1.0) * tr.v[i] + (u3 - 2.0 * u2 + u) * h * tr.mo[i] + (3.0 * u2 - 2.0 * u3) * tr.v[i + 1] + (u3 - u2) * h * tr.mi[i + 1]
    }

    pub fn eval(&self, t: f64) -> Flat {
        let mut o = [0.0; N];
        for g in 0..16 {
            let l = self.lag[g];
            let tt = if l != 0.0 { clamp01(t - l * ss(0.0, 3.0 * l, t) * (1.0 - ss(1.0 - 3.0 * l, 1.0, t))) } else { t };
            for c in blk(g) {
                o[c] = self.at_track(&self.tracks[c], tt);
            }
        }
        o
    }
}

// ---------------------------------------------------------------- gait foot path
struct Foot {
    z: f64,
    y: f64,
    curl: f64,
    swing: f64,
}
fn foot(ph: f64, stride: f64, duty: f64, lift: f64) -> Foot {
    let ph = frac(ph);
    let half = stride * duty / 2.0;
    if ph < duty {
        return Foot { z: half - stride * ph, y: 0.0, curl: 0.0, swing: 0.0 };
    }
    let u = (ph - duty) / (1.0 - duty);
    let h = 1.0 - duty;
    let m = -stride * h;
    let (u2, u3) = (u * u, u * u * u);
    let z = (2.0 * u3 - 3.0 * u2 + 1.0) * -half + (u3 - 2.0 * u2 + u) * m + (3.0 * u2 - 2.0 * u3) * half + (u3 - u2) * m;
    let y = lift * (PI * u.powf(0.85)).sin().powf(1.25);
    Foot { z, y, curl: (PI * u.powf(0.7)).sin().powf(2.0), swing: (PI * u).sin() }
}

pub const WALK_STRIDE: f64 = 40.0;
pub const RUN_STRIDE: f64 = 100.0;
const WALK_DUTY: f64 = 0.62;
const RUN_DUTY: f64 = 0.27;
pub const HIT: f64 = 0.4;
const REACH_X: f64 = 5.0;
pub const REACH_Z: f64 = 40.0;
const HERO: f64 = -45.0 * DEG;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipId {
    Idle, Walk, Run, Sit, Loading, LieDown, Sleep, Wake, PawLeft, PawRight, PawBoth, SpinFall, Purr360, Stretch, Meow, Roll, Groom, Nuzzle, Stalk,
}

impl ClipId {
    pub fn name(self) -> &'static str {
        use ClipId::*;
        match self {
            Idle => "idle", Walk => "walk", Run => "run", Sit => "sit", Loading => "loading", LieDown => "lieDown", Sleep => "sleep",
            Wake => "wake", PawLeft => "pawLeft", PawRight => "pawRight", PawBoth => "pawBoth", SpinFall => "spinFall",
            Purr360 => "purr360", Stretch => "stretch", Meow => "meow", Roll => "roll", Groom => "groom", Nuzzle => "nuzzle",
            Stalk => "stalk",
        }
    }
    pub fn from_name(n: &str) -> Option<ClipId> {
        use ClipId::*;
        Some(match n {
            "idle" => Idle, "walk" => Walk, "run" => Run, "sit" => Sit, "loading" => Loading, "lieDown" => LieDown, "sleep" => Sleep,
            "wake" => Wake, "pawLeft" => PawLeft, "pawRight" => PawRight, "pawBoth" => PawBoth, "spinFall" => SpinFall,
            "purr360" => Purr360, "stretch" => Stretch, "meow" => Meow, "roll" => Roll, "groom" => Groom, "nuzzle" => Nuzzle,
            "stalk" => Stalk,
            _ => return None,
        })
    }
    pub fn duration(self) -> f64 {
        use ClipId::*;
        match self {
            Idle => 4.0, Walk => 0.72, Run => 0.44, Sit => 4.0, Loading => 3.2, LieDown => 2.1, Sleep => 3.6, Wake => 2.8,
            PawLeft => 0.42, PawRight => 0.42, PawBoth => 0.52, SpinFall => 3.6, Purr360 => 2.6, Stretch => 2.8, Meow => 1.1,
            Roll => 0.64, Groom => 4.2, Nuzzle => 2.2, Stalk => 2.0,
        }
    }
    pub fn looping(self) -> bool {
        use ClipId::*;
        matches!(self, Idle | Walk | Run | Sit | Loading | Sleep | Stretch | Roll)
    }
}

pub struct Clips {
    idle0: Flat,
    stand: Flat,
    sit: Flat,
    sit_tall: Flat,
    sit_loaf: Flat,
    sit_lazy: Flat,
    lie: Seq,
    wake: Seq,
    paw_l: (Seq, Seq),
    paw_r: (Seq, Seq),
    both: Seq,
    purr: Seq,
    fall: Seq,
    spin_acc: Vec<f64>,
    groom: Seq,
    nuzzle: Seq,
    stalk: Seq,
    arch: Flat,
    lean: Flat,
    yawn: Flat,
    ball: Flat,
    sleep0: Flat,
    sleep_base: Flat,
}

pub fn clips() -> &'static Clips {
    static C: OnceLock<Clips> = OnceLock::new();
    C.get_or_init(Clips::build)
}

fn stance(o: &[(usize, f64)]) -> Flat {
    ov(&make(&[(PY, 28.0), (PZ, -16.5), (CY, 29.5), (CZ, 14.0), (HY, 53.0), (HZ, 23.0)]), o)
}

fn shake(p: &mut Flat, t: f64, a: f64, b: f64, n: f64) {
    if t <= a || t >= b {
        return;
    }
    let u = (t - a) / (b - a);
    let e = (PI * u).sin().powf(1.2);
    let (w, wl) = (sn(n * u), sn(n * u - 0.16));
    p[HROLL] += 15.0 * DEG * e * w;
    p[HYAW] += 13.0 * DEG * e * w;
    p[ELS] += 20.0 * DEG * e * (0.6 - wl);
    p[ERS] += 20.0 * DEG * e * (0.6 + wl);
    p[CROLL] += 4.0 * DEG * e * sn(n * u - 0.1);
    p[TCSIDE] -= 14.0 * DEG * e * sn(n * u - 0.3);
    p[EOPEN] *= 1.0 - 0.95 * ss(0.0, 0.2, u) * (1.0 - ss(0.8, 1.0, u));
}

/// Turn on the spot: every planted foot counter-rotates in cat space (`clips.js turnFeet`).
fn turn_feet(p: &mut Flat, yaw: f64, per: f64, duty: f64, lift: f64, amp: f64, phases: &[(usize, f64)]) {
    for &(k, ph0) in phases {
        let ph = frac(yaw / per - ph0);
        let (mut a, mut y, mut c) = (0.0, 0.0, 0.0);
        if ph < duty {
            a = per * (duty / 2.0 - ph);
        } else {
            let u = (ph - duty) / (1.0 - duty);
            a = per * duty * (ss(0.0, 1.0, u) - 0.5);
            y = (PI * u).sin();
            c = y * y;
        }
        a *= amp;
        let (x, z) = (p[k], p[k + 2]);
        p[k] = x * a.cos() + z * a.sin();
        p[k + 2] = z * a.cos() - x * a.sin();
        p[k + 1] += lift * amp * y;
        p[k + 3] = p[k + 3].max(0.9 * amp * c);
    }
}
const TROT: [(usize, f64); 4] = [(FLX, 0.0), (BRX, 0.04), (FRX, 0.5), (BLX, 0.54)];

fn both_legs(o: &[(usize, f64)], l: [f64; 4]) -> Vec<(usize, f64)> {
    let mut v = o.to_vec();
    v.extend([(FLX, l[0]), (FLY, l[1]), (FLZ, l[2]), (FLC, l[3]), (FRX, -l[0]), (FRY, l[1]), (FRZ, l[2]), (FRC, l[3])]);
    v
}

impl Clips {
    fn build() -> Clips {
        let stand = stance(&[(TLIFT, 50.0 * DEG), (TCUP, 55.0 * DEG), (TSIDE, 0.0), (TCSIDE, 0.0)]);
        let idle0 = idle_p(&stand, 0.0);
        let sit = make(&[
            (PY, 14.0), (PZ, -6.0), (CY, 33.0), (CZ, 3.5), (HY, 62.5), (HZ, 12.0), (HYAW, 0.47), (HROLL, 0.15), (HPITCH, -0.04),
            (FLX, 7.5), (FLZ, 18.0), (FRX, -7.5), (FRZ, 18.0), (BLX, 16.0), (BLZ, 8.0), (BRX, -16.0), (BRZ, 8.0),
            (TLIFT, 0.0), (TSIDE, 2.35), (TCUP, 0.0), (TCSIDE, -2.1),
        ]);
        let sit_tall = ov(&sit, &[
            (PY, 15.0), (PZ, -7.0), (CY, 37.0), (CZ, 4.0), (HY, 68.0), (HZ, 13.0), (HYAW, 0.3), (HROLL, 0.05), (HPITCH, -0.12),
            (FLX, 5.5), (FLZ, 16.0), (FRX, -5.5), (FRZ, 16.0), (ELP, -6.0 * DEG), (ELS, -5.0 * DEG), (ERP, -6.0 * DEG), (ERS, -5.0 * DEG),
            (TSIDE, 2.2), (TCSIDE, -1.6), (TCUP, 0.4),
        ]);
        let sit_loaf = make(&[
            (PY, 11.0), (PZ, -11.0), (CY, 13.0), (CZ, 6.0), (HY, 32.0), (HZ, 16.0), (HYAW, 0.4), (HROLL, 0.1), (HPITCH, 0.04),
            (FLX, 5.0), (FLZ, 11.0), (FLC, 1.0), (FRX, -5.0), (FRZ, 11.0), (FRC, 1.0), (BLX, 11.0), (BLZ, -4.0), (BLC, 0.6), (BRX, -11.0), (BRZ, -4.0), (BRC, 0.6),
            (ELP, 4.0 * DEG), (ERP, 4.0 * DEG), (TLIFT, -5.0 * DEG), (TSIDE, 112.0 * DEG), (TCUP, 0.0), (TCSIDE, 0.0), (EOPEN, 0.5), (SHSCALE, 1.05),
        ]);
        let sit_lazy = ov(&sit, &[
            (PX, -5.0), (PY, 9.0), (PZ, -8.0), (PROLL, 0.35), (CX, -2.0), (CY, 27.0), (CZ, 3.0), (CROLL, 0.2),
            (HX, 0.0), (HY, 54.0), (HZ, 12.0), (HYAW, 0.55), (HROLL, 0.4), (HPITCH, 0.06),
            (BLX, 21.0), (BLY, 0.0), (BLZ, 26.0), (BLC, 0.0), (BRX, -13.0), (BRZ, 1.0), (BRC, 0.5), (FLX, 11.0), (FLZ, 18.0), (FRX, -3.0), (FRZ, 16.0),
            (TSIDE, 1.7), (TCSIDE, -0.9), (EOPEN, 0.65),
        ]);
        let sleep_base = make(&[
            (PX, 6.0), (PY, 12.0), (PZ, -15.0), (CX, -2.0), (CY, 12.0), (CZ, 5.0),
            (HX, 4.0), (HY, 14.0), (HZ, 22.0), (HYAW, 52.0 * DEG), (HPITCH, 10.0 * DEG), (HROLL, 14.0 * DEG),
            (ELP, 8.0 * DEG), (ELS, 6.0 * DEG), (ERP, 8.0 * DEG), (ERS, 4.0 * DEG),
            (FLX, 13.0), (FLZ, 9.0), (FLC, 1.0), (FRX, -4.0), (FRZ, 16.0), (FRC, 1.0),
            (BLX, 17.0), (BLZ, 1.0), (BLC, 0.6), (BRX, -9.0), (BRZ, -10.0), (BRC, 0.6),
            (TLIFT, -10.0 * DEG), (TSIDE, 84.0 * DEG), (TCUP, 0.0), (TCSIDE, 140.0 * DEG), (EOPEN, 0.0), (SHSCALE, 1.05),
        ]);
        let sleep0 = sleep_p(&sleep_base, 0.0);

        // lieDown: idle -> sleep
        let sit_p = ov(&sit, &[(EOPEN, 1.0), (HPITCH, 3.0 * DEG)]);
        let down = ov(&sit, &[
            (PY, 11.0), (PZ, -12.0), (CY, 12.0), (CZ, 6.0), (HY, 32.0), (HZ, 16.0), (HPITCH, 6.0 * DEG), (HYAW, 8.0 * DEG),
            (FLX, 8.0), (FLZ, 24.0), (FRX, -8.0), (FRZ, 24.0), (BLX, 13.0), (BLZ, -5.0), (BRX, -12.0), (BRZ, -6.0),
            (TSIDE, 112.0 * DEG), (TCSIDE, 0.0), (EOPEN, 0.78),
        ]);
        let curl = ov(&sleep_base, &[
            (PY, 13.0), (HY, 22.0), (HX, 5.0), (HZ, 21.0), (HYAW, 36.0 * DEG), (HROLL, 5.0 * DEG), (HPITCH, 2.0 * DEG), (CY, 13.0),
            (FLZ, 19.0), (FLC, 0.6), (FRZ, 19.0), (FRC, 0.6), (TCSIDE, 100.0 * DEG), (EOPEN, 0.08),
        ]);
        let settle = ov(&sleep0, &[(RSQUASH, 0.95), (HY, 13.2), (FZZZ, 0.0)]);
        let lie = Seq::new(
            &[(0.0, idle0, false), (0.26, sit_p, false), (0.36, ov(&sit_p, &[(HY, 61.0)]), false), (0.58, down, false), (0.78, curl, false), (0.9, settle, false), (1.0, sleep0, false)],
            &[(G_TAIL, 0.05), (G_EARL, 0.03), (G_EARR, 0.03), (G_HEAD, 0.02)],
        );

        // wake: sleep -> idle
        let peek = ov(&sleep_base, &[(HY, 24.0), (HX, 8.0), (HYAW, 26.0 * DEG), (HROLL, 4.0 * DEG), (HPITCH, 0.0), (EOPEN, 0.55), (FZZZ, 0.0)]);
        let rise = ov(&idle0, &[
            (PY, 21.0), (PZ, -14.0), (CY, 19.0), (CZ, 7.0), (HY, 40.0), (HZ, 18.0), (HPITCH, 4.0 * DEG), (FLZ, 20.0), (FRZ, 20.0),
            (TLIFT, 30.0 * DEG), (TSIDE, 20.0 * DEG), (TCSIDE, 30.0 * DEG), (EOPEN, 0.6),
        ]);
        let bow = ov(&idle0, &[
            (PY, 32.0), (PZ, -18.0), (CY, 13.0), (CZ, 7.0), (HY, 27.0), (HZ, 21.0), (HPITCH, -8.0 * DEG),
            (FLX, 11.0), (FLZ, 38.0), (FRX, -11.0), (FRZ, 38.0), (BLX, 11.0), (BLZ, -18.0), (BRX, -11.0), (BRZ, -18.0),
            (ELP, 13.0 * DEG), (ELS, 10.0 * DEG), (ERP, 13.0 * DEG), (ERS, 10.0 * DEG), (TLIFT, 88.0 * DEG), (TCUP, 55.0 * DEG), (EOPEN, 0.0),
        ]);
        let bow2 = ov(&bow, &[(PY, 33.5), (PZ, -19.0), (CY, 11.5), (HY, 25.0), (HPITCH, -14.0 * DEG), (FLZ, 40.0), (FRZ, 40.0), (TLIFT, 96.0 * DEG), (TCUP, 40.0 * DEG)]);
        let up = ov(&idle0, &[(PY, 27.0), (CY, 31.0), (CZ, 15.0), (HY, 55.0), (HZ, 24.0), (HPITCH, -3.0 * DEG), (EOPEN, 0.35)]);
        let wake = Seq::new(
            &[
                (0.0, sleep0, false), (0.13, peek, false), (0.2, ov(&peek, &[(HY, 24.6)]), false), (0.34, rise, false), (0.46, bow, false),
                (0.6, bow2, false), (0.74, up, false), (0.9, ov(&idle0, &[]), false), (1.0, idle0, false),
            ],
            &[(G_TAIL, 0.035), (G_EARL, 0.025), (G_EARR, 0.025)],
        );

        // paw swats: two wind-ups blended by heading
        let paw_keys = |i0: &Flat, near: bool| -> Seq {
            let mut wind = if near {
                ov(i0, &[
                    (RYAW, 24.0 * DEG), (PX, 0.0), (PY, 21.0), (PZ, -13.0), (CX, -4.0), (CY, 36.0), (CZ, 7.0), (CROLL, 10.0 * DEG),
                    (HX, -9.0), (HY, 57.0), (HZ, 14.0), (HYAW, 2.0 * DEG), (HPITCH, 2.0 * DEG), (HROLL, -16.0 * DEG),
                    (FLX, 38.0), (FLY, 55.0), (FLZ, 10.0), (FLC, 0.1),
                ])
            } else {
                ov(i0, &[
                    (RYAW, 0.0), (PX, 0.0), (PY, 21.0), (PZ, -15.0), (CX, -4.0), (CY, 36.0), (CZ, 2.0), (CROLL, 10.0 * DEG),
                    (HX, -9.0), (HY, 57.0), (HZ, 6.0), (HYAW, 4.0 * DEG), (HPITCH, 2.0 * DEG), (HROLL, -14.0 * DEG),
                    (FLX, 27.0), (FLY, 47.0), (FLZ, 26.0), (FLC, 0.15),
                ])
            };
            for (i, v) in [(FRZ, 16.0), (ELP, 10.0 * DEG), (ERP, 10.0 * DEG), (TSIDE, -10.0 * DEG), (TCSIDE, -24.0 * DEG)] {
                wind[i] = v;
            }
            let hit = ov(i0, &[
                (PX, 0.0), (PY, 26.5), (PZ, -12.0), (CX, 2.0), (CY, 20.5), (CZ, 18.0), (CROLL, 7.0 * DEG),
                (HX, 0.0), (HY, 39.0), (HZ, 25.0), (HYAW, 6.0 * DEG), (HPITCH, 14.0 * DEG), (HROLL, 5.0 * DEG),
                (FLX, REACH_X), (FLY, 0.0), (FLZ, REACH_Z), (FLC, 0.0), (FRZ, 16.0),
                (ELP, 24.0 * DEG), (ELS, 6.0 * DEG), (ERP, 24.0 * DEG), (ERS, 6.0 * DEG),
                (TLIFT, 60.0 * DEG), (TSIDE, 4.0 * DEG), (TCSIDE, 4.0 * DEG),
            ]);
            let press = ov(&hit, &[(CY, 19.8), (HY, 38.0), (FLZ, REACH_Z + 0.6)]);
            let lift = ov(i0, &[(CY, 28.0), (CZ, 14.5), (HY, 50.0), (HZ, 23.5), (HPITCH, 4.0 * DEG), (FLX, 9.0), (FLY, 7.0), (FLZ, 25.0), (FLC, 0.5)]);
            Seq::new(
                &[(0.0, *i0, false), (0.24, wind, false), (HIT, hit, true), (0.55, press, false), (0.76, lift, false), (1.0, *i0, false)],
                &[(G_TAIL, 0.07), (G_EARL, 0.03), (G_EARR, 0.03)],
            )
        };
        let paw_l = (paw_keys(&idle0, false), paw_keys(&idle0, true));
        let mi = mirror(&idle0);
        let paw_r = (paw_keys(&mi, false), paw_keys(&mi, true));

        // both paws
        let b = |o: &[(usize, f64)], l: [f64; 4]| ov(&idle0, &both_legs(o, l));
        let crouch = b(&[(PY, 22.0), (PZ, -15.0), (CY, 25.0), (CZ, 9.0), (HX, 0.0), (HY, 46.0), (HZ, 19.0), (HPITCH, 6.0 * DEG), (ELP, 8.0 * DEG), (ERP, 8.0 * DEG)], [11.0, 4.0, 19.0, 0.5]);
        let rear = b(
            &[
                (PX, 0.0), (PY, 21.0), (PZ, -13.0), (CX, 0.0), (CY, 43.0), (CZ, 0.0), (HX, 0.0), (HY, 65.0), (HZ, 6.0), (HYAW, 0.0), (HPITCH, -4.0 * DEG), (HROLL, 0.0),
                (ELP, 10.0 * DEG), (ELS, 8.0 * DEG), (ERP, 10.0 * DEG), (ERS, 8.0 * DEG), (TLIFT, 25.0 * DEG), (TCUP, 50.0 * DEG), (TSIDE, 0.0), (TCSIDE, 0.0), (EOPEN, 1.12),
            ],
            [39.0, 58.0, 9.0, 0.1],
        );
        let bhit = b(
            &[
                (PX, 0.0), (PY, 28.0), (PZ, -11.0), (CX, 0.0), (CY, 19.5), (CZ, 18.0), (HX, 0.0), (HY, 37.0), (HZ, 26.0), (HYAW, 0.0), (HPITCH, 16.0 * DEG), (HROLL, 0.0),
                (ELP, 28.0 * DEG), (ELS, 10.0 * DEG), (ERP, 28.0 * DEG), (ERS, 10.0 * DEG), (TLIFT, 72.0 * DEG), (TSIDE, 0.0), (TCSIDE, 0.0),
            ],
            [7.5, 0.0, REACH_Z, 0.0],
        );
        let bpress = ov(&bhit, &[(CY, 18.6), (HY, 35.5)]);
        let blift = b(&[(CY, 28.0), (CZ, 14.5), (HX, 0.0), (HY, 50.0), (HZ, 23.5), (HPITCH, 4.0 * DEG)], [9.5, 6.0, 25.0, 0.5]);
        let both = Seq::new(
            &[(0.0, idle0, false), (0.07, crouch, false), (0.27, rear, false), (HIT, bhit, true), (0.56, bpress, false), (0.78, blift, false), (1.0, idle0, false)],
            &[(G_TAIL, 0.07), (G_EARL, 0.03), (G_EARR, 0.03)],
        );

        // purr360
        let pdown = ov(&idle0, &[(CY, 27.0), (HY, 49.0), (HPITCH, 6.0 * DEG), (PY, 26.0), (TLIFT, 60.0 * DEG)]);
        let proud = ov(&idle0, &[(CY, 32.0), (CZ, 14.0), (PY, 29.5), (HY, 57.0), (HZ, 22.0), (HPITCH, -7.0 * DEG), (TLIFT, 90.0 * DEG), (TCUP, 6.0 * DEG)]);
        let purr = Seq::new(
            &[(0.0, idle0, false), (0.07, pdown, false), (0.17, proud, false), (0.84, proud, false), (0.93, ov(&idle0, &[(CY, 28.5), (HY, 51.0)]), false), (1.0, idle0, false)],
            &[(G_TAIL, 0.03), (G_EARL, 0.02), (G_EARR, 0.02)],
        );

        // spinFall
        let wide: Vec<(usize, f64)> = vec![(FLX, 14.0), (FLZ, 19.0), (FRX, -14.0), (FRZ, 19.0), (BLX, 14.0), (BLZ, -19.0), (BRX, -14.0), (BRZ, -19.0)];
        let iw = ov(&idle0, &wide);
        let fwind = ov(&idle0, &[(RYAW, -26.0 * DEG), (CY, 22.0), (PY, 21.0), (HY, 42.0), (HYAW, -14.0 * DEG), (TSIDE, 20.0 * DEG), (TCSIDE, 40.0 * DEG), (ELP, 8.0 * DEG), (ERP, 8.0 * DEG)]);
        let fspin = ov(&iw, &[
            (CY, 26.0), (PY, 24.0), (HY, 48.0), (HPITCH, -2.0 * DEG), (ELP, 8.0 * DEG), (ELS, 14.0 * DEG), (ERP, 8.0 * DEG), (ERS, 14.0 * DEG),
            (TLIFT, 30.0 * DEG), (TCUP, 10.0 * DEG), (TSIDE, -25.0 * DEG), (TCSIDE, -95.0 * DEG), (EDIZZY, 0.7),
        ]);
        let teeter_a = ov(&iw, &[
            (RROLL, -10.0 * DEG), (CX, 6.0), (CY, 24.0), (PX, 3.0), (PY, 22.0), (HX, 12.0), (HY, 44.0), (HROLL, -18.0 * DEG), (HPITCH, 4.0 * DEG),
            (TLIFT, 45.0 * DEG), (TSIDE, 25.0 * DEG), (TCSIDE, 60.0 * DEG), (EDIZZY, 1.0), (FRY, 9.0), (FRX, -14.0), (FRZ, 21.0), (FRC, 0.3), (BRY, 4.0),
        ]);
        let teeter_b = ov(&iw, &[
            (RROLL, 13.0 * DEG), (RYAW, -10.0 * DEG), (CX, -6.0), (CY, 25.0), (PX, -4.0), (PY, 22.0), (HX, -14.0), (HY, 45.0), (HROLL, 20.0 * DEG), (HPITCH, -6.0 * DEG),
            (TLIFT, 60.0 * DEG), (TSIDE, -20.0 * DEG), (TCSIDE, -50.0 * DEG), (EDIZZY, 1.0), (FLY, 17.0), (FLX, 18.0), (FLZ, 22.0), (FLC, 0.2), (BLY, 9.0), (BLX, 17.0),
        ]);
        let fside = ov(&idle0, &[
            (RROLL, 90.0 * DEG), (RYAW, -30.0 * DEG), (RX, 24.0), (RZ, 6.0), (RY, 7.0), (CY, 25.0), (CZ, 11.0), (PY, 25.0),
            (HX, -2.0), (HY, 38.0), (HZ, 27.0), (HYAW, 8.0 * DEG), (HPITCH, 40.0 * DEG),
            (FLX, 12.0), (FLY, -6.0), (FLZ, 18.0), (FRX, -6.0), (FRY, -8.0), (FRZ, 23.0), (BLX, 12.0), (BLY, -6.0), (BLZ, -18.0), (BRX, -6.0), (BRY, -8.0), (BRZ, -23.0),
            (TLIFT, 25.0 * DEG), (TSIDE, -10.0 * DEG), (TCUP, 25.0 * DEG), (TCSIDE, 0.0), (EDIZZY, 1.0),
        ]);
        let flie = ov(&fside, &[
            (RROLL, 150.0 * DEG), (RYAW, -35.0 * DEG), (RX, 12.0), (RZ, 9.0), (RY, 9.0), (HY, 34.0), (HYAW, -25.0 * DEG), (HPITCH, 62.0 * DEG),
            (FLX, 24.0), (FLY, -13.0), (FLZ, 13.0), (FRX, -24.0), (FRY, -9.0), (FRZ, 12.0), (BLX, 26.0), (BLY, -8.0), (BLZ, -22.0), (BRX, -18.0), (BRY, -13.0), (BRZ, -22.0),
            (TSIDE, 0.0), (TCUP, -20.0 * DEG), (TCSIDE, -55.0 * DEG),
        ]);
        let flop = ov(&flie, &[
            (RROLL, 162.0 * DEG), (RY, 13.0), (HPITCH, 50.0 * DEG), (FLX, 28.0), (FLY, -14.0), (FLZ, 18.0), (BLX, 30.0), (BLY, -8.0), (BLZ, -28.0),
            (FRX, -23.0), (FRY, -10.0), (BRX, -21.0), (BRY, -14.0), (TCUP, 20.0 * DEG),
        ]);
        let getup = ov(&idle0, &[
            (RROLL, 34.0 * DEG), (RYAW, -14.0 * DEG), (RX, 8.0), (RY, 3.0), (CY, 18.0), (PY, 17.0), (HX, 5.0), (HY, 37.0), (HZ, 21.0), (HPITCH, 14.0 * DEG), (HROLL, -16.0 * DEG),
            (EDIZZY, 0.5), (FLX, 15.0), (FLZ, 20.0), (FRX, -6.0), (FRZ, 17.0), (BLX, 14.0), (BRX, -7.0),
        ]);
        let fstand = ov(&iw, &[(CY, 25.0), (PY, 23.5), (HY, 46.0), (HPITCH, 5.0 * DEG)]);
        let fall = Seq::new(
            &[
                (0.0, idle0, false), (0.05, fwind, false), (0.13, fspin, false), (0.34, fspin, false), (0.43, teeter_a, false), (0.51, teeter_b, false),
                (0.57, fside, true), (0.61, flop, false), (0.65, flie, false), (0.82, flie, false), (0.885, getup, false), (0.925, fstand, false), (1.0, idle0, false),
            ],
            &[(G_TAIL, 0.02), (G_EARL, 0.012), (G_EARR, 0.012)],
        );
        let spin_acc = {
            let n = 200usize;
            let v = |u: f64| (u / 0.14).min(1.0) * (1.0 - u).powf(0.75);
            let mut acc = vec![0.0];
            for i in 0..n {
                let x = acc[i] + v((i as f64 + 0.5) / n as f64);
                acc.push(x);
            }
            acc
        };

        // social
        let glift = ov(&sit, &[(CY, 32.0), (CZ, 5.0), (HYAW, 0.15), (HPITCH, 22.0 * DEG), (HROLL, 0.05), (FLX, 3.0), (FLY, 38.0), (FLZ, 21.0), (FLC, 1.0)]);
        let gwipe = ov(&glift, &[(HYAW, 0.1), (HPITCH, 32.0 * DEG), (HROLL, -22.0 * DEG), (ELP, 30.0 * DEG), (FLX, 5.0), (FLY, 56.0), (FLZ, 17.0), (FLC, 0.8)]);
        let groom = Seq::new(
            &[(0.0, sit, false), (0.15, glift, false), (0.55, glift, false), (0.68, gwipe, false), (0.8, gwipe, false), (0.9, glift, false), (1.0, sit, false)],
            &[(G_TAIL, 0.07), (G_EARL, 0.03)],
        );
        let lean_n = ov(&idle0, &[(CY, 28.0), (CZ, 17.0), (HY, 47.0), (HZ, 30.0), (HPITCH, 12.0 * DEG), (TLIFT, 75.0 * DEG), (TCUP, 70.0 * DEG), (EOPEN, 0.25), (EHAPPY, 1.0)]);
        let nuzzle = Seq::new(&[(0.0, idle0, false), (0.2, lean_n, false), (0.8, lean_n, false), (1.0, idle0, false)], &[(G_TAIL, 0.06)]);
        let stalk_low = ov(&idle0, &[
            (PY, 17.0), (PZ, -14.0), (CY, 15.0), (CZ, 15.0), (HY, 28.0), (HZ, 28.0), (HPITCH, -6.0 * DEG),
            (FLZ, 24.0), (FLC, 0.3), (FRZ, 24.0), (FRC, 0.3), (BLZ, -12.0), (BRZ, -12.0),
            (ELP, -5.0 * DEG), (ELS, -6.0 * DEG), (ERP, -5.0 * DEG), (ERS, -6.0 * DEG),
            (TLIFT, -8.0 * DEG), (TCUP, 15.0 * DEG), (TSIDE, 0.0), (TCSIDE, 0.0), (EOPEN, 1.15), (SHSCALE, 1.08),
        ]);
        let stalk = Seq::new(&[(0.0, idle0, false), (0.25, stalk_low, false), (1.0, stalk_low, false)], &[(G_TAIL, 0.05)]);

        let arch = ov(&stand, &[
            (PY, 34.0), (PZ, -14.0), (CY, 33.0), (CZ, 12.0), (HY, 44.0), (HZ, 25.0), (HYAW, 0.2), (HPITCH, 8.0 * DEG),
            (FLX, 7.0), (FLZ, 14.0), (FRX, -7.0), (FRZ, 14.0), (BLX, 7.0), (BLZ, -13.0), (BRX, -7.0), (BRZ, -13.0),
            (ELP, 18.0 * DEG), (ELS, 10.0 * DEG), (ERP, 18.0 * DEG), (ERS, 10.0 * DEG),
            (TLIFT, 82.0 * DEG), (TCUP, 18.0 * DEG), (TSIDE, 0.0), (TCSIDE, 0.0), (EOPEN, 0.35),
        ]);
        let lean = ov(&stand, &[
            (PY, 26.0), (PZ, -13.0), (CY, 25.0), (CZ, 17.0), (HY, 46.0), (HZ, 29.0), (HYAW, 0.0), (HPITCH, -4.0 * DEG),
            (FLZ, 20.0), (FRZ, 20.0), (ELP, 8.0 * DEG), (ERP, 8.0 * DEG),
            (TLIFT, 25.0 * DEG), (TCUP, 30.0 * DEG), (TSIDE, 0.0), (TCSIDE, 0.0), (EOPEN, 0.3),
        ]);
        let yawn = ov(&sit, &[(HY, 64.0), (HZ, 10.0), (HYAW, 0.25), (HROLL, 0.05), (HPITCH, -0.34), (CY, 35.0)]);
        let ball = make(&[
            (RPIVOT, 22.0), (PY, 18.0), (PZ, -10.0), (CY, 26.0), (CZ, 0.0), (HY, 21.0), (HZ, 14.0), (HPITCH, 32.0 * DEG),
            (FLX, 7.0), (FLY, 3.0), (FLZ, 6.0), (FLC, 1.0), (FRX, -7.0), (FRY, 3.0), (FRZ, 6.0), (FRC, 1.0),
            (BLX, 9.0), (BLY, 2.0), (BLZ, -2.0), (BLC, 1.0), (BRX, -9.0), (BRY, 2.0), (BRZ, -2.0), (BRC, 1.0),
            (TLIFT, -115.0 * DEG), (TCUP, -120.0 * DEG), (TGROUND, 0.0),
        ]);
        Clips { idle0, stand, sit, sit_tall, sit_loaf, sit_lazy, lie, wake, paw_l, paw_r, both, purr, fall, spin_acc, groom, nuzzle, stalk, arch, lean, yawn, ball, sleep0, sleep_base }
    }
}

// ---------------------------------------------------------------- base clips as free functions of their stances
fn idle_p(stand: &Flat, t: f64) -> Flat {
    let mut p = *stand;
    let br = 0.5 - 0.5 * cs(2.0 * t);
    p[CY] += 0.9 * br;
    p[PY] += 0.5 * br;
    p[HY] += 1.4 * (0.5 - 0.5 * cs(2.0 * t - 0.08));
    p[HX] += 0.9 * sn(t);
    p[HYAW] += 6.0 * DEG * bump(t, 0.62, 0.2);
    p[HROLL] += 4.0 * DEG * bump(t, 0.62, 0.22);
    p[PX] += 0.7 * sn(t);
    p[CX] += 0.7 * sn(t);
    p[TSIDE] += 14.0 * DEG * sn(t);
    p[TCSIDE] += 30.0 * DEG * sn(t - 0.14);
    p[TCUP] += 8.0 * DEG * sn(2.0 * t - 0.2);
    p[EOPEN] = 1.0 - bump(t, 0.3, 0.035) - 0.0;
    let fl = bump(t, 0.545, 0.022) + 0.7 * bump(t, 0.6, 0.022);
    p[ELS] += 24.0 * DEG * fl;
    p[ELP] += 14.0 * DEG * fl;
    p
}

fn sleep_p(base: &Flat, t: f64) -> Flat {
    let mut p = *base;
    let br = 0.5 - 0.5 * cs(t);
    p[RSQUASH] = 1.0 + 0.035 * br;
    p[CY] += 1.3 * br;
    p[PY] += 1.0 * br;
    p[HY] += 0.7 * (0.5 - 0.5 * cs(t - 0.08));
    p[TCSIDE] += 5.0 * DEG * br;
    let fl = bump(t, 0.72, 0.03) + 0.6 * bump(t, 0.79, 0.03);
    p[ELS] += 14.0 * DEG * fl;
    p[FZZZ] = 1.0;
    p[FPHASE] = t;
    p
}

pub const MEOW_UP: f64 = 0.17;
pub const MEOW_DOWN: f64 = 0.72;
pub const MEOW_END: f64 = 0.95;
pub fn meow_at(t: f64) -> f64 {
    ss(0.03, MEOW_UP, t) * (1.0 - ss(MEOW_DOWN, MEOW_END, t)) - 0.16 * bump(t, 0.03, 0.05)
}

/// Adds the scream, strength `e`, to pose `p`; `clock` in seconds drives the tremble (`clips.js scream`).
pub fn scream(p: &mut Flat, e: f64, loud: f64, clock: f64) {
    let k = e * (0.6 + 0.4 * loud);
    let o = clamp01(e);
    let q = e.max(0.0) * loud;
    for (i, v) in [
        (PY, -1.5), (CY, 3.0), (CZ, 1.5), (HY, 6.0), (HZ, 3.0), (HPITCH, -19.0 * DEG),
        (ELP, 20.0 * DEG), (ELS, 16.0 * DEG), (ERP, 20.0 * DEG), (ERS, 16.0 * DEG), (TLIFT, 16.0 * DEG), (TCUP, -22.0 * DEG),
    ] {
        p[i] += v * k;
    }
    p[MOPEN] = p[MOPEN].max(o * (0.62 + 0.38 * loud) * (1.0 + 0.07 * (clock * 41.0).sin()));
    p[HX] += 0.5 * q * (clock * 67.0).sin();
    p[HROLL] += 1.6 * DEG * q * (clock * 53.0).sin();
    p[EHAPPY] = p[EHAPPY].max(ss(0.3, 0.7, e));
    p[FMEOW] = p[FMEOW].max(o);
    p[FLOUD] = loud;
    p[FBOIL] = (clock * 7.0).floor() % 3.0;
}

impl Clips {
    /// `clip.pose(t, heading)`; only the paw swats read `heading`.
    pub fn pose(&self, id: ClipId, t: f64, heading: f64) -> Flat {
        use ClipId::*;
        match id {
            Idle => idle_p(&self.stand, t),
            Walk => self.walk(t),
            Run => self.run(t),
            Sit => self.sit_p(0, t),
            Loading => self.loading(t),
            LieDown => self.lie_down(t),
            Sleep => sleep_p(&self.sleep_base, t),
            Wake => self.wake_p(t),
            PawLeft => self.paw_pose(t, wide(heading, 1.0), 1.0),
            PawRight => self.paw_pose(t, wide(heading, -1.0), -1.0),
            PawBoth => self.paw_both(t, heading),
            SpinFall => self.spin_fall(t),
            Purr360 => self.purr360(t),
            Stretch => self.stretch_at(t, 0.0),
            Meow => {
                let mut p = self.idle0;
                scream(&mut p, meow_at(t), 1.0, t * 1.1);
                p
            }
            Roll => self.roll(t),
            Groom => self.groom_p(t),
            Nuzzle => self.nuzzle_p(t),
            Stalk => self.stalk_p(t),
        }
    }

    pub fn idle0(&self) -> Flat {
        self.idle0
    }

    fn walk(&self, t: f64) -> Flat {
        let mut p = stance(&[]);
        for (k, ph, front, left) in [(BLX, 0.0, false, true), (FLX, 0.25, true, true), (BRX, 0.5, false, false), (FRX, 0.75, true, false)] {
            let f = foot(t - ph, WALK_STRIDE, WALK_DUTY, if front { 10.5 } else { 9.0 });
            let s = if left { 1.0 } else { -1.0 };
            p[k + 2] += f.z;
            p[k + 1] = f.y;
            p[k + 3] = 0.8 * f.curl;
            p[k] = s * (8.6 - 1.4 * f.swing);
        }
        p[PY] = 27.4 + 1.3 * cs(2.0 * t - 0.62);
        p[CY] = 29.0 + 1.3 * cs(2.0 * t - 0.62 - 0.5);
        p[PX] = 1.6 * cs(t - 0.31);
        p[CX] = 1.4 * cs(t - 0.56);
        p[PROLL] = 6.0 * DEG * cs(t - 0.31);
        p[CROLL] = 5.0 * DEG * cs(t - 0.56);
        p[HY] = 52.0 + 1.2 * cs(2.0 * t - 1.28);
        p[HZ] = 24.5 + 0.8 * cs(2.0 * t - 0.3);
        p[HX] = 1.0 * cs(t - 0.62);
        p[HPITCH] = 3.0 * DEG + 2.2 * DEG * cs(2.0 * t - 0.2);
        p[HROLL] = -2.0 * DEG * cs(t - 0.6);
        p[ELP] = 5.0 * DEG + 3.0 * DEG * cs(2.0 * t - 0.45);
        p[ERP] = p[ELP];
        p[TLIFT] = 48.0 * DEG + 4.0 * DEG * cs(2.0 * t - 0.8);
        p[TCUP] = 62.0 * DEG + 9.0 * DEG * cs(2.0 * t - 1.05);
        p[TSIDE] = 12.0 * DEG * cs(t - 0.45);
        p[TCSIDE] = 30.0 * DEG * cs(t - 0.68);
        p
    }

    fn run(&self, t: f64) -> Flat {
        let mut p = stance(&[]);
        let ext = cs(t - 0.36);
        let air = 0.5 + 0.5 * cs(2.0 * t - 0.74);
        for (k, ph, front, left) in [(BLX, 0.0, false, true), (BRX, 0.07, false, false), (FRX, 0.43, true, false), (FLX, 0.51, true, true)] {
            let s = if left { 1.0 } else { -1.0 };
            let f = foot(t - ph, RUN_STRIDE, RUN_DUTY, if front { 13.0 } else { 12.0 });
            p[k + 2] = (if front { 22.0 } else { -16.0 }) + f.z;
            p[k + 1] = f.y;
            p[k + 3] = 0.9 * f.curl;
            p[k] = s * (if front { 7.5 } else { 9.0 });
        }
        p[PY] = 26.0 + 4.0 * air + 4.5 * cs(t - 0.86);
        p[CY] = 27.0 + 4.0 * air + 4.0 * cs(t - 0.3);
        p[PZ] = -16.0 - 4.5 * ext;
        p[CZ] = 14.0 + 5.0 * ext;
        p[HY] = 47.0 + 4.0 * air + 2.6 * cs(t - 0.36);
        p[HZ] = 27.0 + 5.0 * ext;
        p[HPITCH] = 7.0 * DEG - 6.0 * DEG * cs(t - 0.42);
        p[ELP] = 18.0 * DEG + 7.0 * DEG * cs(t - 0.62);
        p[ERP] = p[ELP];
        p[ELS] = 6.0 * DEG;
        p[ERS] = 6.0 * DEG;
        p[TLIFT] = 20.0 * DEG + 13.0 * DEG * cs(t - 0.16);
        p[TCUP] = 12.0 * DEG + 28.0 * DEG * cs(t - 0.42);
        p[TSIDE] = 5.0 * DEG * sn(t);
        p[TCSIDE] = 10.0 * DEG * sn(t - 0.15);
        p[TWAVE] = 0.1;
        p[TPHASE] = -TAU * t;
        p[SHSCALE] = 1.0 - 0.1 * air;
        p[SHALPHA] = 1.0 - 0.15 * air;
        p
    }

    /// The five ways to sit (`SITS[var]`).
    pub fn sit_p(&self, var: usize, t: f64) -> Flat {
        match var {
            1 => {
                let mut p = self.sit_tall;
                let br = 0.5 - 0.5 * cs(2.0 * t);
                p[CY] += 0.8 * br;
                p[HY] += 1.1 * (0.5 - 0.5 * cs(2.0 * t - 0.08));
                let (l, r) = (win(t, 0.12, 0.38, 0.08), win(t, 0.58, 0.84, 0.08));
                p[HYAW] += 0.42 * l - 0.32 * r;
                p[HROLL] -= 0.06 * l - 0.05 * r;
                p[ELOOKX] = 0.7 * l - 0.6 * r;
                p[TCSIDE] += 10.0 * DEG * sn(t - 0.1);
                p[TCUP] += 18.0 * DEG * bump(t, 0.47, 0.06);
                p[EOPEN] = 1.0 - bump(t, 0.5, 0.03);
                let fl = bump(t, 0.25, 0.025);
                p[ELS] += 18.0 * DEG * fl;
                p
            }
            2 => {
                let mut p = self.sit_loaf;
                let br = 0.5 - 0.5 * cs(t);
                p[RSQUASH] = 1.0 + 0.025 * br;
                p[CY] += 0.9 * br;
                p[HY] += 0.6 * (0.5 - 0.5 * cs(t - 0.1));
                p[EOPEN] = 0.5 - 0.42 * win(t, 0.3, 0.55, 0.06);
                p[TCSIDE] += 12.0 * DEG * bump(t, 0.75, 0.08);
                let fl = bump(t, 0.85, 0.025);
                p[ERS] += 20.0 * DEG * fl;
                p[ERP] += 10.0 * DEG * fl;
                p
            }
            3 => {
                let mut p = self.sit_lazy;
                let br = 0.5 - 0.5 * cs(2.0 * t);
                p[CY] += 0.9 * br;
                p[HY] += 1.1 * (0.5 - 0.5 * cs(2.0 * t - 0.08));
                p[HROLL] += 3.0 * DEG * sn(t);
                p[BLY] += 2.5 * bump(t, 0.62, 0.06);
                p[TCSIDE] += 14.0 * DEG * sn(t - 0.1);
                p[EOPEN] = 0.75 - 0.7 * bump(t, 0.35, 0.04);
                p
            }
            4 => {
                let mut p = self.sit;
                let br = 0.5 - 0.5 * cs(2.0 * t);
                p[CY] += 0.9 * br;
                p[HY] += 1.2 * (0.5 - 0.5 * cs(2.0 * t - 0.08));
                let (a, b) = (win(t, 0.1, 0.4, 0.07), win(t, 0.6, 0.9, 0.07));
                p[HROLL] += 14.0 * DEG * a - 12.0 * DEG * b;
                p[HX] += 2.0 * a - 1.6 * b;
                p[HPITCH] -= 4.0 * DEG * (a + b);
                p[ELP] -= 8.0 * DEG;
                p[ERP] -= 8.0 * DEG;
                p[ELS] += 6.0 * DEG * b;
                p[ERS] += 6.0 * DEG * a;
                p[EOPEN] = 1.08 - bump(t, 0.5, 0.03);
                p[TCSIDE] += 16.0 * DEG * sn(t - 0.1);
                p[TSIDE] += 4.0 * DEG * sn(t);
                p
            }
            _ => {
                let mut p = self.sit;
                let br = 0.5 - 0.5 * cs(2.0 * t);
                p[CY] += 0.9 * br;
                p[HY] += 1.3 * (0.5 - 0.5 * cs(2.0 * t - 0.08));
                p[HX] += 0.5 * sn(t);
                p[HROLL] += 3.0 * DEG * sn(t);
                p[TCSIDE] += 16.0 * DEG * sn(t - 0.1);
                p[TSIDE] += 4.0 * DEG * sn(t);
                p[TCUP] += 14.0 * DEG * bump(t, 0.55, 0.13);
                p[EOPEN] = 1.0 - bump(t, 0.4, 0.035);
                let fl = bump(t, 0.7, 0.025);
                p[ERS] += 22.0 * DEG * fl;
                p[ERP] += 12.0 * DEG * fl;
                p
            }
        }
    }

    fn loading(&self, t: f64) -> Flat {
        let mut p = self.sit;
        let br = 0.5 - 0.5 * cs(2.0 * t);
        p[CY] += 0.8 * br;
        p[HY] += 1.3 * (0.5 - 0.5 * cs(2.0 * t - 0.08));
        let (a, b) = (win(t, 0.12, 0.46, 0.09), win(t, 0.58, 0.92, 0.09));
        p[HROLL] += 9.0 * DEG * a - 8.0 * DEG * b;
        p[HX] += 1.6 * a - 1.4 * b;
        p[ELS] += 5.0 * DEG * a;
        p[ERS] += 5.0 * DEG * b;
        p[ELOOKX] = 0.0;
        p[EOPEN] = 1.0 - bump(t, 0.53, 0.03);
        p[TCSIDE] += 16.0 * DEG * sn(t - 0.1);
        p[TSIDE] += 4.0 * DEG * sn(t);
        p[SPALPHA] = 1.0;
        p[SPPHASE] = frac(0.75 + 4.0 * t);
        p
    }

    fn lie_down(&self, t: f64) -> Flat {
        let mut p = self.lie.eval(t);
        p[EOPEN] *= 1.0 - bump(t, 0.33, 0.045);
        p[BLY] += 3.5 * bump(t, 0.12, 0.07);
        p[BRY] += 3.5 * bump(t, 0.19, 0.07);
        p[FLY] += 3.0 * bump(t, 0.43, 0.05);
        p[FRY] += 3.0 * bump(t, 0.5, 0.05);
        p[FZZZ] = ss(0.92, 1.0, t);
        p[FPHASE] = 0.0;
        p
    }

    fn wake_p(&self, t: f64) -> Flat {
        let mut p = self.wake.eval(t);
        p[FZZZ] = 1.0 - ss(0.0, 0.09, t);
        p[FPHASE] = 0.0;
        p[FLY] += 4.0 * bump(t, 0.27, 0.05) + 3.0 * bump(t, 0.4, 0.05) + 5.0 * bump(t, 0.66, 0.05);
        p[FRY] += 4.0 * bump(t, 0.31, 0.05) + 3.0 * bump(t, 0.43, 0.05) + 5.0 * bump(t, 0.7, 0.05);
        let q = win(t, 0.44, 0.62, 0.05) * (t * 230.0).sin();
        p[TCSIDE] += 8.0 * DEG * q;
        shake(&mut p, t, 0.76, 0.93, 3.5);
        p[EOPEN] *= 1.0 - bump(t, 0.17, 0.03);
        p
    }
}

fn wide(h: f64, side: f64) -> f64 {
    ss(-0.6, 0.6, -side * h.sin()).max(ss(-0.1, 0.6, -h.cos()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StretchKind {
    Front,
    Arch,
    Back,
    Yawn,
}
impl StretchKind {
    pub const ALL: [StretchKind; 5] = [StretchKind::Front, StretchKind::Front, StretchKind::Arch, StretchKind::Back, StretchKind::Yawn];
    pub fn from_name(n: &str) -> Option<StretchKind> {
        Some(match n {
            "front" => StretchKind::Front,
            "arch" => StretchKind::Arch,
            "back" => StretchKind::Back,
            "yawn" => StretchKind::Yawn,
            _ => return None,
        })
    }
}

pub const SIT_VARIANTS: usize = 5;
pub const HERO_YAW: f64 = HERO;

impl Clips {
    fn paw_pose(&self, t: f64, w: f64, side: f64) -> Flat {
        let (f, n) = if side > 0.0 { &self.paw_l } else { &self.paw_r };
        let mut p = lerp(&f.eval(t), &n.eval(t), w);
        let (c, s) = (p[RYAW].cos(), p[RYAW].sin());
        for k in [FRX, BLX, BRX] {
            let (x, z) = (p[k], p[k + 2]);
            p[k] = x * c - z * s;
            p[k + 2] = z * c + x * s;
        }
        p[FIMPL] = if t < HIT { 0.0 } else { clamp01(1.0 - (t - HIT) / 0.36).powf(1.4) };
        if t >= HIT {
            p[FPHASE] = if t < 1.0 { clamp01((t - HIT) / 0.36) } else { 0.0 };
        }
        if side > 0.0 { p } else { mirror(&p) }
    }

    fn paw_both(&self, t: f64, heading: f64) -> Flat {
        let mut p = self.both.eval(t);
        let a = -38.0 * DEG * heading.sin() * ss(0.04, 0.24, t) * (1.0 - ss(0.28, HIT, t));
        p[RYAW] += a;
        for k in [BLX, BRX] {
            let (x, z) = (p[k], p[k + 2]);
            p[k] = x * a.cos() - z * a.sin();
            p[k + 2] = z * a.cos() + x * a.sin();
        }
        let imp = if t < HIT { 0.0 } else { clamp01(1.0 - (t - HIT) / 0.36).powf(1.4) };
        p[FIMPL] = imp;
        p[FIMPR] = imp;
        if t >= HIT {
            p[FPHASE] = if t < 1.0 { clamp01((t - HIT) / 0.36) } else { 0.0 };
        }
        p
    }

    fn purr360(&self, t: f64) -> Flat {
        let mut p = self.purr.eval(t);
        let e = win(t, 0.07, 0.95, 0.1);
        let u = clamp01((t - 0.09) / 0.8);
        let s = 0.16;
        let yaw = TAU * (if u < s { u * u / (2.0 * s) } else if u > 1.0 - s { (1.0 - s) - (1.0 - u) * (1.0 - u) / (2.0 * s) } else { u - s / 2.0 }) / (1.0 - s);
        p[RYAW] = if t >= 0.89 { TAU } else { yaw };
        let steps = 6.0;
        let ph = p[RYAW] / TAU * steps;
        let ry = p[RYAW];
        turn_feet(&mut p, ry, TAU / steps, 0.56, 12.0, win(t, 0.08, 0.92, 0.07), &TROT);
        let hop = 0.5 - 0.5 * cs(2.0 * ph - 0.05);
        p[CY] += 1.9 * e * hop;
        p[PY] += 1.6 * e * (0.5 - 0.5 * cs(2.0 * ph - 0.12));
        p[HY] += 2.0 * e * (0.5 - 0.5 * cs(2.0 * ph - 0.16));
        p[HROLL] += 7.0 * DEG * e * sn(ph - 0.1);
        p[HYAW] += 14.0 * DEG * e;
        p[CROLL] += 4.0 * DEG * e * sn(ph);
        p[PROLL] -= 4.0 * DEG * e * sn(ph);
        p[TWAVE] += 0.1 * e;
        p[TPHASE] = -TAU * 9.0 * t;
        p[TCSIDE] += 9.0 * DEG * e * (TAU * 17.0 * t).sin() - 10.0 * DEG * e * win(t, 0.1, 0.9, 0.15);
        p[EHAPPY] = ss(0.09, 0.14, t) * (1.0 - ss(0.9, 0.95, t));
        p[FPURR] = e;
        p[FHEARTS] = win(t, 0.16, 0.97, 0.1);
        p[FPHASE] = if t < 1.0 { frac(t * 2.0) } else { 0.0 };
        p
    }

    fn spin_yaw(&self, t: f64) -> f64 {
        let n = 200usize;
        let u = clamp01((t - 0.05) / (0.4 - 0.05)) * n as f64;
        let i = (n - 1).min(u.floor() as usize);
        3.0 * TAU * mix(self.spin_acc[i], self.spin_acc[i + 1], u - i as f64) / self.spin_acc[n]
    }

    fn spin_fall(&self, t: f64) -> Flat {
        let mut p = self.fall.eval(t);
        // slide: root.x / root.z are world offsets, so the slide is baked into the joints
        {
            let (dx, dz, c, s) = (p[RX], p[RZ], p[RROLL].cos(), p[RROLL].sin());
            p[RX] = 0.0;
            p[RZ] = 0.0;
            for k in [PX, CX, HX, FLX, FRX, BLX, BRX] {
                p[k] += dx * c;
                p[k + 1] -= dx * s;
                p[k + 2] += dz;
            }
        }
        let u = clamp01((t - 0.05) / (0.4 - 0.05));
        let whirl = self.spin_yaw(t);
        let e = win(t, 0.07, 0.43, 0.05);
        p[RYAW] += whirl;
        turn_feet(&mut p, whirl, TAU * 0.42, 0.5, 12.0, e, &TROT);
        p[RX] += 3.5 * e * sn(whirl / TAU);
        p[RZ] += 3.5 * e * cs(whirl / TAU);
        p[RROLL] += 6.0 * DEG * e * sn(u * 3.0);
        p[HROLL] += 9.0 * DEG * e * sn(u * 3.0 - 0.12);
        let d = win(t, 0.64, 0.85, 0.05);
        let w = (t - 0.64) / 0.115;
        p[FLZ] += 3.5 * d * sn(w);
        p[BLZ] += 3.0 * d * sn(w - 0.3);
        p[FRZ] += 2.0 * d * sn(w - 0.5);
        p[BRY] += 2.0 * d * sn(w - 0.2);
        p[HROLL] += 7.0 * DEG * d * sn(w * 0.5);
        p[TCUP] += 40.0 * DEG * bump(t, 0.745, 0.05);
        p[EDIZZY] = ss(0.12, 0.2, t) * (1.0 - ss(0.885, 0.9, t));
        shake(&mut p, t, 0.885, 0.985, 3.0);
        p[EPHASE] = if t < 0.92 { 3.0 * t * TAU } else { 0.0 };
        p[FSTARS] = ss(0.52, 0.6, t) * (1.0 - ss(0.85, 0.9, t));
        p[FPHASE] = if t < 0.95 { frac(t * 3.0) } else { 0.0 };
        p
    }

    /// The long stretch with something under the front paws; `h` = its height (`clips.js stretchAt`).
    pub fn stretch_at(&self, t: f64, h: f64) -> Flat {
        let u = clamp01(h / 34.0);
        let br = 0.5 - 0.5 * cs(2.0 * t);
        let pull = 0.5 - 0.5 * cs(t);
        let mut p = ov(&self.idle0, &[
            (PX, 0.0), (PY, 32.0 - 2.0 * u), (PZ, -20.0 - 1.5 * pull),
            (CX, 0.0), (CY, 15.5 + 8.0 * u + 0.6 * br), (CZ, 11.0 - pull),
            (HX, 0.0), (HY, 32.0 + 27.0 * u + 0.8 * br), (HZ, 21.0 - 9.0 * u - pull), (HYAW, 0.0), (HROLL, 3.0 * DEG * sn(t)), (HPITCH, (4.0 - 2.0 * u) * DEG),
            (ELP, 14.0 * DEG), (ELS, 8.0 * DEG), (ERP, 14.0 * DEG), (ERS, 8.0 * DEG),
            (TLIFT, 74.0 * DEG), (TCUP, 34.0 * DEG), (TSIDE, 12.0 * DEG * sn(t)), (TCSIDE, 34.0 * DEG * sn(t - 0.14)),
        ]);
        for (f, b, s) in [(FLX, BLX, 1.0), (FRX, BRX, -1.0)] {
            p[f] = s * (6.5 - u);
            p[f + 1] = h;
            p[f + 2] = REACH_Z;
            p[f + 3] = 0.0;
            p[b + 2] = -22.0;
        }
        p[EOPEN] = 1.0 - bump(t, 0.5, 0.05);
        p
    }

    /// The timed stretches that hold nothing (`STRETCHES`), plus the front one (`stretchAt(t, 0)`).
    pub fn stretch_kind(&self, kind: StretchKind, t: f64) -> Flat {
        match kind {
            StretchKind::Front => self.stretch_at(t, 0.0),
            StretchKind::Arch => {
                let mut p = self.arch;
                let up = 0.5 - 0.5 * cs(t);
                p[PY] += 2.5 * up;
                p[CY] += 3.0 * up;
                p[HY] -= 2.0 * up;
                p[RSQUASH] = 1.0 + 0.03 * up;
                p[TCSIDE] += 8.0 * DEG * (t * 160.0).sin() * up;
                p
            }
            StretchKind::Back => {
                let mut p = self.lean;
                let (a, b) = (win(t, 0.06, 0.44, 0.09), win(t, 0.56, 0.94, 0.09));
                p[BRZ] -= 20.0 * a;
                p[BRY] += 6.0 * a;
                p[BLZ] -= 20.0 * b;
                p[BLY] += 6.0 * b;
                p[PX] += 1.5 * a - 1.5 * b;
                p[TSIDE] += 10.0 * DEG * (b - a);
                p
            }
            StretchKind::Yawn => {
                let mut p = self.yawn;
                let o = win(t, 0.18, 0.62, 0.1);
                p[MOPEN] = 0.95 * o;
                p[HPITCH] -= 0.12 * o;
                p[HY] += 1.5 * o;
                p[ELP] += 24.0 * DEG * o;
                p[ERP] += 24.0 * DEG * o;
                p[ELS] += 10.0 * DEG * o;
                p[ERS] += 10.0 * DEG * o;
                p[EOPEN] = 1.0 - 0.98 * win(t, 0.14, 0.7, 0.06);
                p[FLZ] += 4.0 * o;
                p[FRZ] += 4.0 * o;
                p[TCUP] += 30.0 * DEG * o;
                p
            }
        }
    }

    fn roll(&self, t: f64) -> Flat {
        let mut p = self.ball;
        let a = TAU * t;
        p[RPITCH] = a;
        let under = (0.5 + 0.5 * cs(a - 130.0 * DEG)).powf(1.5);
        p[ELP] = (10.0 + 85.0 * under) * DEG;
        p[ERP] = p[ELP];
        p[RY] = 2.0 * under;
        p[SHSCALE] = 1.0 - 0.06 * under;
        p
    }

    fn groom_p(&self, t: f64) -> Flat {
        let mut p = self.groom.eval(t);
        let lick = win(t, 0.15, 0.58, 0.04);
        let beat = 0.5 - 0.5 * cs(t * 14.0);
        p[HPITCH] += 9.0 * DEG * lick * beat;
        p[MOPEN] = 0.22 * lick * beat;
        let rub = win(t, 0.62, 0.86, 0.03);
        p[FLY] += 4.0 * rub * sn(t * 10.0);
        p[HROLL] += 0.08 * rub * sn(t * 10.0);
        p[EOPEN] = 1.0 - 0.65 * win(t, 0.1, 0.92, 0.05);
        p[TCSIDE] += 16.0 * DEG * sn(t * 2.0);
        p
    }

    fn nuzzle_p(&self, t: f64) -> Flat {
        let mut p = self.nuzzle.eval(t);
        let r = win(t, 0.2, 0.8, 0.06);
        p[HROLL] += 26.0 * DEG * r * sn(t * 3.0);
        p[HYAW] += 14.0 * DEG * r * sn(t * 3.0 + 0.25);
        p[HX] += 3.0 * r * sn(t * 3.0);
        p[FHEARTS] = r;
        p[FPURR] = r;
        p
    }

    fn stalk_p(&self, t: f64) -> Flat {
        let mut p = self.stalk.eval(t);
        let w = ss(0.5, 0.6, t);
        p[PX] += 2.6 * w * sn(t * 16.0);
        p[PY] += 1.2 * w * (0.5 - 0.5 * cs(t * 32.0));
        p[TCSIDE] += 35.0 * DEG * sn(t * 6.0) * ss(0.25, 0.4, t);
        p
    }

    pub fn sleep_base(&self) -> Flat {
        self.sleep_base
    }
}
