//! Port of `makeYarn` in `www/pet-app.js:111-399`: one ball of yarn per cat, floor physics in the cat's projection.
//! Drawing is the render lane's; this keeps the state and publishes it as a `YarnView`.

use super::chan::clamp;
use super::rng::Rng;
use crate::contract::YarnView;
use std::f64::consts::PI;

pub fn se() -> f64 {
    (22.0 * PI / 180.0).sin()
}
pub fn ce() -> f64 {
    (22.0 * PI / 180.0).cos()
}

#[derive(Debug, Clone)]
pub struct Ball {
    pub x: f64,
    pub z: f64,
    pub y: f64,
    pub vx: f64,
    pub vz: f64,
    pub vy: f64,
    pub r: f64,
    pub tail: Vec<(f64, f64)>,
    pub m: [f64; 9],
}

#[derive(Debug, Clone)]
pub struct Yarn {
    pub b: Ball,
    pub x0: f64,
    pub x1: f64,
    pub z0: f64,
    pub z1: f64,
    placed: bool,
}

fn fresh_tail(b: &Ball) -> Vec<(f64, f64)> {
    (0..15)
        .map(|i| {
            let i = i as f64;
            (b.x + b.r * 0.2 + i * b.r * 0.2, b.z + b.r * 0.5 + (i * 0.62).sin() * b.r * 0.42)
        })
        .collect()
}

impl Yarn {
    pub fn new() -> Yarn {
        Yarn {
            b: Ball { x: 0.0, z: 0.0, y: 0.0, vx: 0.0, vz: 0.0, vy: 0.0, r: 18.0, tail: Vec::new(), m: [0.8, 0.36, 0.48, -0.6, 0.48, 0.64, 0.0, -0.8, 0.6] },
            x0: 0.0,
            x1: 1.0,
            z0: 0.0,
            z1: 1.0,
            placed: false,
        }
    }

    pub fn bounds(&mut self, left: f64, w: f64, top: f64, bottom: f64, scale: f64, reset: bool) {
        let b = &mut self.b;
        b.r = 16.0 * scale;
        if reset {
            self.placed = false;
            b.tail.clear();
            b.vx = 0.0;
            b.vz = 0.0;
            b.vy = 0.0;
            b.y = 0.0;
        }
        let m = b.r + 12.0;
        self.x0 = left + m;
        self.x1 = (self.x0 + 10.0).max(left + w - m - b.r * 0.4);
        self.z0 = (top + m * 1.2) / se();
        self.z1 = (self.z0 + 10.0).max((bottom - b.r * 0.8) / se());
        if !self.placed {
            self.placed = true;
            b.x = left + w * 0.72;
            b.z = (top + (bottom - top) * 0.78) / se();
            b.tail = fresh_tail(b);
        }
        b.x = clamp(b.x, self.x0, self.x1);
        b.z = clamp(b.z, self.z0, self.z1);
    }

    pub fn toss(&mut self, x: f64, y: f64, rng: &mut Rng) {
        let b = &mut self.b;
        b.x = clamp(x, self.x0, self.x1);
        b.z = clamp(y / se(), self.z0, self.z1);
        b.y = 65.0;
        let ang = rng.next() * (PI * 2.0);
        b.vx = ang.cos() * 420.0;
        b.vz = ang.sin() * 420.0;
        b.vy = 260.0;
        b.tail = fresh_tail(b);
    }

    fn roll(&mut self, dx: f64, dz: f64) {
        let l = dx.hypot(dz);
        if l < 1e-4 {
            return;
        }
        let b = &mut self.b;
        let a = l / b.r;
        let (ux, uz) = (dz / l, -dx / l);
        let (c, s) = (a.cos(), a.sin());
        let t = 1.0 - c;
        let r = [t * ux * ux + c, -s * uz, t * ux * uz, s * uz, c, -s * ux, t * ux * uz, s * ux, t * uz * uz + c];
        let m = b.m;
        let mut o = [0.0; 9];
        for i in 0..3 {
            for j in 0..3 {
                o[i * 3 + j] = r[i * 3] * m[j] + r[i * 3 + 1] * m[3 + j] + r[i * 3 + 2] * m[6 + j];
            }
        }
        b.m = o;
    }

    pub fn push(&mut self, vx: f64, vz: f64, up: f64) {
        let b = &mut self.b;
        b.vx += vx;
        b.vz += vz;
        b.vy = b.vy.max(up);
        let v = b.vx.hypot(b.vz);
        let cap = 1500.0;
        if v > cap {
            b.vx *= cap / v;
            b.vz *= cap / v;
        }
    }

    pub fn carry(&mut self, x: f64, z: f64, dt: f64) {
        let (dx, dz) = (x - self.b.x, z - self.b.z);
        let q = 1.0 - (-dt / 0.06).exp();
        let k = 1.0 / dt.max(0.004);
        self.b.x = x;
        self.b.z = z;
        self.b.y = 0.0;
        self.b.vy = 0.0;
        self.roll(dx, dz);
        self.b.vx += (dx * k - self.b.vx) * q;
        self.b.vz += (dz * k - self.b.vz) * q;
    }

    pub fn step(&mut self, dt: f64, is_held: bool) {
        let v = if is_held { 0.0 } else { self.b.vx.hypot(self.b.vz) };
        let home = 1.0 - (-dt / 0.09).exp();
        if !is_held {
            // x then z, each pulled back into the box
            let b = &mut self.b;
            let o = if b.x < self.x0 { self.x0 - b.x } else if b.x > self.x1 { self.x1 - b.x } else { 0.0 };
            if o != 0.0 {
                b.x += if o.abs() < 0.5 { o } else { o * home };
                b.vx = 0.0;
            }
            let o = if b.z < self.z0 { self.z0 - b.z } else if b.z > self.z1 { self.z1 - b.z } else { 0.0 };
            if o != 0.0 {
                b.z += if o.abs() < 0.5 { o } else { o * home };
                b.vz = 0.0;
            }
        }
        if v > 0.0 {
            let n = 0.0f64.max(v * (-1.05 * dt).exp() - 46.0 * dt);
            let k = n / v;
            self.b.vx *= k;
            self.b.vz *= k;
            let (dx, dz) = (self.b.vx * dt, self.b.vz * dt);
            self.b.x += dx;
            self.b.z += dz;
            self.roll(dx, dz);
            let b = &mut self.b;
            if b.x < self.x0 && b.vx < 0.0 {
                b.x = self.x0;
                b.vx = b.vx.abs() * 0.72;
            }
            if b.x > self.x1 && b.vx > 0.0 {
                b.x = self.x1;
                b.vx = -b.vx.abs() * 0.72;
            }
            if b.z < self.z0 && b.vz < 0.0 {
                b.z = self.z0;
                b.vz = b.vz.abs() * 0.72;
            }
            if b.z > self.z1 && b.vz > 0.0 {
                b.z = self.z1;
                b.vz = -b.vz.abs() * 0.72;
            }
        }
        let b = &mut self.b;
        if b.y > 0.0 || b.vy > 0.0 {
            b.vy -= 1500.0 * dt;
            b.y += b.vy * dt;
            if b.y <= 0.0 {
                b.y = 0.0;
                b.vy = if b.vy < -90.0 { -b.vy * 0.42 } else { 0.0 };
            }
        }
        let (mut px, mut pz) = (b.x, b.z);
        let mut gap = b.r * 0.55;
        let r = b.r;
        for (i, p) in b.tail.iter_mut().enumerate() {
            let (dx, dz) = (p.0 - px, p.1 - pz);
            let hl = dx.hypot(dz);
            let l = if hl == 0.0 { 1.0 } else { hl };
            if l > gap {
                let (nx, nz) = (dx / l, dz / l);
                let kink = (l - gap).min(gap) * 0.5 * (i as f64 * 0.75).sin();
                p.0 = px + nx * gap - nz * kink;
                p.1 = pz + nz * gap + nx * kink;
            }
            px = p.0;
            pz = p.1;
            gap = r * 0.24;
        }
    }

    /// The ball's on-screen centre in surface CSS px.
    pub fn center(&self) -> (f64, f64) {
        (self.b.x, self.b.z * se() - (self.b.y + self.b.r) * ce())
    }

    /// Damage box of the ball and its tail.
    pub fn box2(&self) -> [f64; 4] {
        let b = &self.b;
        let mut x0 = b.x - b.r * 1.6;
        let mut x1 = b.x + b.r * 2.2 + b.y * 0.4;
        let mut y0 = b.z * se() - (b.y + b.r * 2.2) * ce() - 10.0;
        let mut y1 = b.z * se() + b.r * 1.5;
        for p in &b.tail {
            x0 = x0.min(p.0);
            x1 = x1.max(p.0);
            y0 = y0.min(p.1 * se());
            y1 = y1.max(p.1 * se());
        }
        [x0 - 10.0, y0 - 10.0, x1 + 10.0, y1 + 10.0]
    }

    pub fn place_near(&mut self, x: f64, y: f64) {
        let b = &mut self.b;
        b.x = clamp(x + 150.0 * (b.r / 16.0), self.x0, self.x1);
        b.z = clamp((y + 40.0) / se(), self.z0, self.z1);
        b.y = 0.0;
        b.vx = 0.0;
        b.vz = 0.0;
        b.vy = 0.0;
        b.tail = fresh_tail(b);
    }

    pub fn view(&self) -> YarnView {
        YarnView { x: self.b.x, y: self.b.y, z: self.b.z, r: self.b.r, m: self.b.m, tail: self.b.tail.clone() }
    }
}

impl Default for Yarn {
    fn default() -> Yarn {
        Yarn::new()
    }
}
