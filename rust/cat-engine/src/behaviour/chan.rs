//! A pose as a flat array of channels, in the key order of `www/engine/pose.js rest()`. The JS walks poses with
//! `for (k in pose) for (p in pose[k])`; a fixed index per channel does the same without string lookups.

use crate::contract::*;

macro_rules! chan {
    ($n:expr;) => {};
    ($n:expr; $name:ident $($rest:ident)*) => {
        pub const $name: usize = $n;
        chan!($n + 1; $($rest)*);
    };
}

chan!(0;
    RX RY RZ RYAW RPITCH RROLL RPIVOT RSQUASH
    PX PY PZ PROLL
    CX CY CZ CROLL
    HX HY HZ HYAW HPITCH HROLL
    ELP ELS ERP ERS
    FLX FLY FLZ FLC FRX FRY FRZ FRC BLX BLY BLZ BLC BRX BRY BRZ BRC
    TLIFT TSIDE TCUP TCSIDE TWAVE TPHASE TGROUND
    EOPEN ELOOKX ELOOKY EHAPPY EDIZZY EPHASE
    MOPEN
    SPALPHA SPPHASE
    SHALPHA SHSCALE
    FZZZ FHEARTS FSTARS FIMPL FIMPR FPURR FMEOW FLOUD FBOIL FPHASE
    NCH
);
pub const N: usize = NCH;
pub type Flat = [f64; N];

/// Group blocks in `rest()` order: name, first channel, channel count.
pub const GROUPS: [(&str, usize, usize); 16] = [
    ("root", RX, 8), ("pelvis", PX, 4), ("chest", CX, 4), ("head", HX, 6), ("earL", ELP, 2), ("earR", ERP, 2),
    ("legFL", FLX, 4), ("legFR", FRX, 4), ("legBL", BLX, 4), ("legBR", BRX, 4), ("tail", TLIFT, 7), ("eyes", EOPEN, 6),
    ("mouth", MOPEN, 1), ("spinner", SPALPHA, 2), ("shadow", SHALPHA, 2), ("fx", FZZZ, 10),
];
/// Group block (start, len) by index into `GROUPS`.
pub const G_ROOT: usize = 0;
pub const G_PELVIS: usize = 1;
pub const G_CHEST: usize = 2;
pub const G_HEAD: usize = 3;
pub const G_EARL: usize = 4;
pub const G_EARR: usize = 5;
pub const G_TAIL: usize = 10;
pub const G_EYES: usize = 11;
pub const G_MOUTH: usize = 12;
pub const G_SPINNER: usize = 13;
pub const G_SHADOW: usize = 14;
pub const G_FX: usize = 15;
pub fn blk(g: usize) -> std::ops::Range<usize> {
    let (_, s, n) = GROUPS[g];
    s..s + n
}

/// The four legs in the JS `LEGS` order: legFL, legFR, legBL, legBR (first channel = x; +1 y, +2 z, +3 curl).
pub const LEGS: [usize; 4] = [FLX, FRX, BLX, BRX];
/// Angle channels, wrapped when blended or lerped (`pose.js ANG`).
pub const ANG: [usize; 5] = [RYAW, RROLL, RPITCH, HYAW, TPHASE];
pub fn is_ang(i: usize) -> bool {
    ANG.contains(&i)
}
/// Never blended (`controller.js RAW`).
pub fn is_raw(i: usize) -> bool {
    i == EPHASE || i == FPHASE || i == SPPHASE || i == SPALPHA
}
pub fn is_tail(i: usize) -> bool {
    blk(G_TAIL).contains(&i)
}

pub const DEG: f64 = std::f64::consts::PI / 180.0;
pub const TAU: f64 = std::f64::consts::PI * 2.0;

/// `pose.js wrap`.
pub fn wrap(a: f64) -> f64 {
    a.sin().atan2(a.cos())
}

pub fn rest() -> Flat {
    let mut p = [0.0; N];
    p[RSQUASH] = 1.0;
    p[PY] = 25.0; p[PZ] = -15.0;
    p[CY] = 27.0; p[CZ] = 13.0;
    p[HY] = 50.0; p[HZ] = 22.0;
    for (l, x, z) in [(FLX, 10.0, 17.0), (FRX, -10.0, 17.0), (BLX, 10.0, -17.0), (BRX, -10.0, -17.0)] {
        p[l] = x; p[l + 2] = z;
    }
    p[TLIFT] = 35.0 * DEG; p[TCUP] = 40.0 * DEG; p[TGROUND] = 1.0;
    p[EOPEN] = 1.0;
    p[SHALPHA] = 1.0; p[SHSCALE] = 1.0;
    p[FLOUD] = 1.0;
    p
}

/// `pose.js make` / `merge`: `base` with some channels overwritten.
pub fn ov(base: &Flat, o: &[(usize, f64)]) -> Flat {
    let mut p = *base;
    for &(i, v) in o {
        p[i] = v;
    }
    p
}
pub fn make(o: &[(usize, f64)]) -> Flat {
    ov(&rest(), o)
}

/// `pose.js lerp`: angles take the short way round.
pub fn lerp(a: &Flat, b: &Flat, t: f64) -> Flat {
    let mut o = [0.0; N];
    for i in 0..N {
        let (u, v) = (a[i], b[i]);
        o[i] = if is_ang(i) { u + wrap(v - u) * t } else { u + (v - u) * t };
    }
    o
}

/// `clips.js mirror` (the later definition wins in the JS): the same pose seen from the other side.
pub fn mirror(p: &Flat) -> Flat {
    let mut o = *p;
    for (a, b) in [(ELP, ERP), (FLX, FRX), (BLX, BRX)] {
        let n = if a == ELP { 2 } else { 4 };
        for k in 0..n {
            o[a + k] = p[b + k];
            o[b + k] = p[a + k];
        }
    }
    // x, yaw, roll, side, curlSide, lookX negated wherever the group has them; `-v || 0` turns -0 into 0
    for i in [RX, RYAW, RROLL, PX, PROLL, CX, CROLL, HX, HYAW, HROLL, FLX, FRX, BLX, BRX, TSIDE, TCSIDE, ELOOKX] {
        let n = -o[i];
        o[i] = if n == 0.0 { 0.0 } else { n };
    }
    o.swap(FIMPL, FIMPR);
    o
}

/// The pose in the shape the renderer reads.
pub fn to_pose(p: &Flat) -> Pose {
    let leg = |b: usize| Leg { x: p[b], y: p[b + 1], z: p[b + 2], curl: p[b + 3] };
    Pose {
        root: Root { x: p[RX], y: p[RY], z: p[RZ], yaw: p[RYAW], pitch: p[RPITCH], roll: p[RROLL], pivot_y: p[RPIVOT], squash: p[RSQUASH] },
        pelvis: Body { x: p[PX], y: p[PY], z: p[PZ], roll: p[PROLL] },
        chest: Body { x: p[CX], y: p[CY], z: p[CZ], roll: p[CROLL] },
        head: Head { x: p[HX], y: p[HY], z: p[HZ], yaw: p[HYAW], pitch: p[HPITCH], roll: p[HROLL] },
        ear_l: Ear { pitch: p[ELP], splay: p[ELS] },
        ear_r: Ear { pitch: p[ERP], splay: p[ERS] },
        leg_fl: leg(FLX),
        leg_fr: leg(FRX),
        leg_bl: leg(BLX),
        leg_br: leg(BRX),
        tail: Tail { lift: p[TLIFT], side: p[TSIDE], curl_up: p[TCUP], curl_side: p[TCSIDE], wave: p[TWAVE], phase: p[TPHASE], ground: p[TGROUND] },
        eyes: Eyes { open: p[EOPEN], look_x: p[ELOOKX], look_y: p[ELOOKY], happy: p[EHAPPY], dizzy: p[EDIZZY], phase: p[EPHASE] },
        mouth: Mouth { open: p[MOPEN] },
        spinner: Spinner { alpha: p[SPALPHA], phase: p[SPPHASE] },
        shadow: Shadow { alpha: p[SHALPHA], scale: p[SHSCALE] },
        fx: FxPose { zzz: p[FZZZ], hearts: p[FHEARTS], stars: p[FSTARS], impact_l: p[FIMPL], impact_r: p[FIMPR], purr: p[FPURR], meow: p[FMEOW], loud: p[FLOUD], boil: p[FBOIL], phase: p[FPHASE] },
    }
}

/// Smooth helpers shared by clips and controller (`ss`, `mix`, `clamp`, `frac`).
pub fn clamp(v: f64, a: f64, b: f64) -> f64 {
    if v < a { a } else if v > b { b } else { v }
}
pub fn clamp01(v: f64) -> f64 {
    clamp(v, 0.0, 1.0)
}
pub fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
pub fn ss(a: f64, b: f64, x: f64) -> f64 {
    let x = clamp01((x - a) / (b - a));
    x * x * (3.0 - 2.0 * x)
}
pub fn frac(x: f64) -> f64 {
    x - x.floor()
}
/// JS `Math.sign`: 0 for 0, NaN for NaN.
pub fn sign(x: f64) -> f64 {
    if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { x }
}
