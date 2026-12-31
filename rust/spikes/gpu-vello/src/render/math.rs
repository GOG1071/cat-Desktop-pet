//! Vector helpers of `www/engine/rig.js:285-305` and the camera constants (`rig.js:17-18`). f64 like the JS; the cast to f32
//! happens only when a path point is handed to tiny-skia.

use std::f64::consts::PI;

pub const TAU: f64 = PI * 2.0;
/// Camera elevation 22 degrees: sin, cos (the JS computes them from `22 * PI / 180`; the literals are those values).
pub const SE: f64 = 0.374606593415912;
pub const CE: f64 = 0.9271838545667874;
/// `VIEW.head`, `VIEW.headPull` (rig.js:17).
pub const VIEW_HEAD: f64 = 0.8;
pub const VIEW_HEAD_PULL: f64 = 0.85;

#[derive(Clone, Copy, Debug, Default)]
pub struct V {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const fn v(x: f64, y: f64, z: f64) -> V {
    V { x, y, z }
}

pub fn clamp(x: f64, a: f64, b: f64) -> f64 {
    if x < a {
        a
    } else if x > b {
        b
    } else {
        x
    }
}
pub fn smooth(x: f64, a: f64, b: f64) -> f64 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
pub fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
/// JS `Math.min`/`Math.max` on finite numbers.
pub fn min(a: f64, b: f64) -> f64 {
    a.min(b)
}
pub fn max(a: f64, b: f64) -> f64 {
    a.max(b)
}
pub fn add(a: V, b: V, k: f64) -> V {
    v(a.x + b.x * k, a.y + b.y * k, a.z + b.z * k)
}
pub fn sub(a: V, b: V) -> V {
    v(a.x - b.x, a.y - b.y, a.z - b.z)
}
pub fn scale(a: V, k: f64) -> V {
    v(a.x * k, a.y * k, a.z * k)
}
pub fn dot(a: V, b: V) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}
pub fn len(a: V) -> f64 {
    a.x.hypot(a.y).hypot(a.z)
}
/// `nrm(a, f)`: unit vector, or the fallback (default +Z) when `a` is shorter than 1e-6.
pub fn nrm(a: V, fallback: V) -> V {
    let l = len(a);
    if l > 1e-6 {
        v(a.x / l, a.y / l, a.z / l)
    } else {
        fallback
    }
}
pub fn nrm0(a: V) -> V {
    nrm(a, v(0.0, 0.0, 1.0))
}
pub fn lerp_v(a: V, b: V, t: f64) -> V {
    v(mix(a.x, b.x, t), mix(a.y, b.y, t), mix(a.z, b.z, t))
}
pub fn cross(a: V, b: V) -> V {
    v(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
}
/// Quadratic Bezier through three 3D points.
pub fn bez(a: V, b: V, c: V, t: f64) -> V {
    let u = 1.0 - t;
    let (p, q, r) = (u * u, 2.0 * u * t, t * t);
    v(a.x * p + b.x * q + c.x * r, a.y * p + b.y * q + c.y * r, a.z * p + b.z * q + c.z * r)
}
/// Rotate `a` about the unit axis `k`.
pub fn rot(a: V, k: V, ang: f64) -> V {
    let (c, s) = (ang.cos(), ang.sin());
    let d = dot(a, k) * (1.0 - c);
    let x = cross(k, a);
    v(a.x * c + x.x * s + k.x * d, a.y * c + x.y * s + k.y * d, a.z * c + x.z * s + k.z * d)
}

/// Screen point of a 3D point: `x`, `y` in CSS px at scale 1, and the depth towards the camera.
#[derive(Clone, Copy, Debug)]
pub struct P2 {
    pub x: f64,
    pub y: f64,
    pub depth: f64,
}
pub fn project(p: V) -> P2 {
    P2 { x: p.x, y: p.z * SE - p.y * CE, depth: p.z * CE + p.y * SE }
}

/// JS `x % 1` wrapped into 0..1 (`((x % 1) + 1) % 1`).
pub fn frac01(x: f64) -> f64 {
    (x % 1.0 + 1.0) % 1.0
}
