//! The ellipsoid "slices" of the skeleton (`rig.js:503-668`): `slice`, `build`, `supports`, `depthAt`. One `Rig` per thread
//! owns the scratch buffers, like the module-level typed arrays of the JS.

use super::coat::Coat;
use super::math::*;
use super::skeleton::*;
use crate::contract::Pose;

pub const MAX: usize = 190;
pub const NDIR: usize = 48;
pub const BODY: u8 = 0;
pub const TAIL: u8 = 5;
pub const SKULL_P: u8 = 6;
pub const EARL: u8 = 7;
pub const EARR: u8 = 8;
const LX: f64 = 0.34;
const LZ: f64 = 0.13;
const LH: f64 = 34.0;

#[derive(Clone, Copy, Default)]
pub struct Sl {
    pub part: u8,
    pub wy: f64,
    pub cu: f64,
    pub cv: f64,
    pub cw: f64,
    pub quu: f64,
    pub quv: f64,
    pub qvv: f64,
    pub r2: f64,
    pub rad: f64,
    pub ia: f64,
    pub ib: f64,
    pub ic: f64,
    pub gu: f64,
    pub gv: f64,
    pub sg: f64,
    pub fx: f64,
    pub fz: f64,
    pub fxx: f64,
    pub fxz: f64,
    pub fzz: f64,
    pub fmn: f64,
}

#[derive(Clone, Copy)]
pub struct Chain {
    pub part: u8,
    pub a: usize,
    pub b: usize,
    pub rim: u8,
}

pub struct Rig {
    pub sl: Vec<Sl>,
    pub chains: Vec<Chain>,
    pub cs: [f64; NDIR],
    pub sn: [f64; NDIR],
    pub hu: Vec<f64>,
    pub hv: Vec<f64>,
    pub hh: Vec<f64>,
    pub hx: Vec<f64>,
    pub grid: super::field::Grid,
}

impl Rig {
    pub fn new() -> Rig {
        let mut cs = [0.0; NDIR];
        let mut sn = [0.0; NDIR];
        for i in 0..NDIR {
            cs[i] = (i as f64 / NDIR as f64 * TAU).cos();
            sn[i] = (i as f64 / NDIR as f64 * TAU).sin();
        }
        Rig {
            sl: Vec::with_capacity(MAX),
            chains: Vec::new(),
            cs,
            sn,
            hu: vec![0.0; MAX * NDIR],
            hv: vec![0.0; MAX * NDIR],
            hh: vec![0.0; MAX * NDIR],
            hx: vec![0.0; MAX * NDIR],
            grid: super::field::Grid::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn slice(&mut self, pt: u8, c: V, mut xx: f64, mut xy: f64, mut xz: f64, mut yy: f64, mut yz: f64, mut zz: f64, floor: Option<f64>) -> usize {
        assert!(self.sl.len() < MAX, "too many slices");
        if let Some(floor) = floor {
            let (ry, h) = (yy.sqrt(), c.y - floor);
            if h < ry {
                let f = (0.3f64).max(h / ry);
                let s = f.powf(-0.22);
                xy *= f * s;
                yz *= f * s;
                yy *= f * f;
                xx *= s * s;
                xz *= s * s;
                zz *= s * s;
            }
        }
        let (cu, cv, cw) = (c.x, c.z * SE - c.y * CE, c.z * CE + c.y * SE);
        let (a, b, d) = (xx, xz * SE - xy * CE, zz * SE * SE - 2.0 * yz * SE * CE + yy * CE * CE);
        let (e, f) = (xz * CE + xy * SE, zz * SE * CE + yz * (SE * SE - CE * CE) - yy * SE * CE);
        let w = zz * CE * CE + 2.0 * yz * SE * CE + yy * SE * SE;
        let det = (a * d - b * b).max(1e-6);
        let (ia, ib, ic) = (d / det, -b / det, a / det);
        let (gu, gv) = (ia * e + ib * f, ib * e + ic * f);
        let sg = (w - (gu * e + gv * f)).max(0.0);
        let hq = (-c.y.max(0.0) / LH).exp();
        let (kx, kz, hs) = (LX * hq, LZ * hq, LH * (1.0 - hq));
        let fxx = xx + 2.0 * kx * xy + kx * kx * yy;
        let fxz = xz + kx * yz + kz * xy + kx * kz * yy;
        let fzz = zz + 2.0 * kz * yz + kz * kz * yy;
        let (p, q) = ((fxx + fzz) / 2.0, ((fxx - fzz) / 2.0).hypot(fxz));
        let fmn = (if pt >= EARL { p + q } else { p - q }).max(0.0).sqrt();
        self.sl.push(Sl {
            part: pt, wy: c.y, cu, cv, cw, quu: a, quv: b, qvv: d, r2: a + d, rad: ((a + d) / 2.0).sqrt(), ia, ib, ic, gu, gv, sg,
            fx: c.x + LX * hs, fz: c.z + LZ * hs, fxx, fxz, fzz, fmn,
        });
        self.sl.len() - 1
    }

    fn chain(&mut self, part: u8, from: usize, rim: u8) {
        self.chains.push(Chain { part, a: from, b: self.sl.len() - 1, rim });
    }

    pub fn build(&mut self, sk: &mut Skel, pose: &Pose, hi: bool, coat: &Coat) {
        self.sl.clear();
        self.chains.clear();
        let floor = Some(pose.root.y);
        let morph = coat.morph.as_ref();
        let bf = morph.map(|m| m.body_fat).filter(|x| *x != 0.0).unwrap_or(1.0);
        let f = sk.f;
        let (x, y, z) = (f.vec(v(1.0, 0.0, 0.0)), f.vec(v(0.0, 1.0, 0.0)), f.vec(v(0.0, 0.0, 1.0)));
        let cov = |g: fn(V) -> f64, h: fn(V) -> f64| g(x) * h(x) + g(y) * h(y) + g(z) * h(z);
        let (gx, gy, gz): (fn(V) -> f64, fn(V) -> f64, fn(V) -> f64) = (|a| a.x, |a| a.y, |a| a.z);
        let uu = [cov(gx, gx), cov(gx, gy), cov(gx, gz), cov(gy, gy), cov(gy, gz), cov(gz, gz)];
        let ball = |s: &mut Rig, pt: u8, p: V, r: f64, fl: Option<f64>| {
            let q = r * r;
            s.slice(pt, p, uu[0] * q, uu[1] * q, uu[2] * q, uu[3] * q, uu[4] * q, uu[5] * q, fl);
        };

        // torso + neck
        let mut s0 = self.sl.len();
        let (up, sl) = (sk.up, sk.sl);
        let fat = clamp((28.0 / sl.max(8.0)).powf(0.25), 0.93, 1.13) * bf;
        let rp = mix(14.8, 19.0, up) * fat;
        let rm = mix(14.4, 19.0, up) * fat;
        let rc = mix(14.6, 16.4, up) * fat;
        let rn = mix(10.6, 12.6, up) * mix(1.0, bf, 0.5);
        sk.rc = rc;
        sk.rn = rn;
        let (nb, nn) = if hi { (10usize, 8usize) } else { (5, 3) };
        let ruff = coat.ruff();
        for i in 0..=nb {
            let t = i as f64 / nb as f64;
            let r = (1.0 - t) * (1.0 - t) * rp + 2.0 * t * (1.0 - t) * rm + t * t * rc;
            ball(self, BODY, bez(sk.pelvis, sk.mid, sk.chest, t), r, floor);
        }
        for i in 1..=nn {
            let t = i as f64 / nn as f64;
            let ruff_boost = if ruff { 3.8 * (t * PI).sin() } else { 0.0 };
            ball(self, BODY, bez(sk.chest, sk.neck_ctl, sk.head, t), mix(rc, rn, t.sqrt()) + ruff_boost, floor);
        }
        self.chain(BODY, s0, 0);
        sk.chest_at = s0 + nb;

        if ruff {
            let n_pt = bez(sk.chest, sk.neck_ctl, sk.head, 0.36);
            let t_dir = nrm(sub(bez(sk.chest, sk.neck_ctl, sk.head, 0.5), bez(sk.chest, sk.neck_ctl, sk.head, 0.22)), v(0.0, 1.0, 0.0));
            let neg_back = add(v(-sk.back.x, -sk.back.y, -sk.back.z), nrm0(sk.axes[2]), 0.55);
            let fwd = nrm(add(neg_back, t_dir, -dot(neg_back, t_dir)), v(0.0, 0.0, 1.0));
            let side_a = nrm(cross(t_dir, fwd), v(1.0, 0.0, 0.0));
            s0 = self.sl.len();
            for ang in [-1.05f64, -0.52, 0.0, 0.52, 1.05] {
                let dir = add(v(fwd.x * ang.cos(), fwd.y * ang.cos(), fwd.z * ang.cos()), side_a, ang.sin());
                ball(self, BODY, add(n_pt, dir, rc * 0.58), 7.8, floor);
            }
            self.chain(BODY, s0, 0);
        }

        // legs
        for li in 0..4 {
            let l = &sk.legs[li];
            let top = lerp_v(l.hip, if l.front { sk.chest } else { sk.pelvis }, 0.22);
            s0 = self.sl.len();
            let ctl = v(l.knee.x * 1.7 - (l.hip.x + l.paw.x) * 0.35, l.knee.y * 1.7 - (l.hip.y + l.paw.y) * 0.35, l.knee.z * 1.7 - (l.hip.z + l.paw.z) * 0.35);
            let r0 = if l.front { 7.4 } else { mix(8.6, 12.0, up) };
            let r1 = if l.front { 6.4 } else { mix(7.2, 9.5, up) };
            let r2 = 5.1;
            let m = if hi { 8usize } else { 4 };
            let pt = 1 + li as u8;
            for i in 0..=m {
                let t = i as f64 / m as f64;
                ball(self, pt, bez(top, ctl, l.paw, t), (1.0 - t) * (1.0 - t) * r0 + 2.0 * t * (1.0 - t) * r1 + t * t * r2, floor);
            }
            let d = f.vec(l.dir);
            let (a, b) = (4.5 * 4.5, 7.0 * 7.0 - 4.5 * 4.5);
            let e = f.vec(nrm(cross(v(0.0, 1.0, 0.0), l.dir), v(1.0, 0.0, 0.0)));
            let q = 5.2 * 5.2 - a;
            self.slice(
                pt, l.foot,
                uu[0] * a + d.x * d.x * b + e.x * e.x * q, uu[1] * a + d.x * d.y * b + e.x * e.y * q, uu[2] * a + d.x * d.z * b + e.x * e.z * q,
                uu[3] * a + d.y * d.y * b + e.y * e.y * q, uu[4] * a + d.y * d.z * b + e.y * e.z * q, uu[5] * a + d.z * d.z * b + e.z * e.z * q, floor,
            );
            self.chain(pt, s0, 1);
        }

        // tails
        let mut add_tail = |s: &mut Rig, pts: &[V]| {
            let s0 = s.sl.len();
            for i in 0..=TAIL_N {
                ball(s, TAIL, pts[i], tail_r(coat, i as f64), None);
                if hi && i < TAIL_N {
                    let a = pts[i.saturating_sub(1)];
                    let (b, d, e) = (pts[i], pts[i + 1], pts[(i + 2).min(TAIL_N)]);
                    let k = |p: fn(V) -> f64| (9.0 * (p(b) + p(d)) - p(a) - p(e)) / 16.0;
                    ball(s, TAIL, v(k(|p| p.x), k(|p| p.y), k(|p| p.z)), tail_r(coat, i as f64 + 0.5), None);
                }
            }
            s.chain(TAIL, s0, 1);
        };
        add_tail(self, &sk.tail);
        if let Some(t) = &sk.twin_tail {
            add_tail(self, t);
        }

        // skull
        let [a0, a1, a2] = sk.axes;
        let sd = skull_dims(coat);
        let ell = |s: &mut Rig, pt: u8, p: V, ax: V, ay: V, az: V, rx: f64, ry: f64, rz: f64| {
            let (xx, yy, zz) = (rx * rx, ry * ry, rz * rz);
            s.slice(
                pt, p,
                ax.x * ax.x * xx + ay.x * ay.x * yy + az.x * az.x * zz, ax.x * ax.y * xx + ay.x * ay.y * yy + az.x * az.y * zz, ax.x * ax.z * xx + ay.x * ay.z * yy + az.x * az.z * zz,
                ax.y * ax.y * xx + ay.y * ay.y * yy + az.y * az.y * zz, ax.y * ax.z * xx + ay.y * ay.z * yy + az.y * az.z * zz, ax.z * ax.z * xx + ay.z * ay.z * yy + az.z * az.z * zz,
                None,
            );
        };
        s0 = self.sl.len();
        ell(self, SKULL_P, sk.head, a0, a1, a2, sd[0], sd[1], sd[2]);
        self.chain(SKULL_P, s0, 2);

        // ears
        let n_e = if hi { 12usize } else { 6 };
        for (pt, side, e) in [(EARL, 1.0, &pose.ear_l), (EARR, -1.0, &pose.ear_r)] {
            s0 = self.sl.len();
            for i in 0..n_e {
                let t = i as f64 / (n_e - 1) as f64;
                let d = EAR_H * (0.4 * t + 0.6 * t * t);
                let q = ear_point(coat, side, e.pitch, e.splay, d);
                let (ca, sa, cb, sb) = (q.a.cos(), q.a.sin(), q.b.cos(), q.b.sin());
                let m = |x: f64, y: f64, z: f64| -> V {
                    let (y1, z1) = (y * ca - z * sa, y * sa + z * ca);
                    let (x2, y2) = (x * cb - y1 * sb, x * sb + y1 * cb);
                    v(a0.x * x2 + a1.x * y2 + a2.x * z1, a0.y * x2 + a1.y * y2 + a2.y * z1, a0.z * x2 + a1.z * y2 + a2.z * z1)
                };
                ell(self, pt, sk.hp(q.x, q.y, q.z), m(1.0, 0.0, 0.0), m(0.0, 1.0, 0.0), m(0.0, 0.0, 1.0), q.hw, 1.0 + 0.03 * d, q.th);
            }
            self.chain(pt, s0, 3);
            s0 = self.sl.len() - 1;
            ell(self, SKULL_P, sk.head, a0, a1, a2, sd[0] * 0.995, sd[1] * 0.995, sd[2] * 0.995);
            self.chain(pt, s0, 0);
        }
    }

    /// Support points of every projected ellipse in NDIR/step directions.
    pub fn supports(&mut self, step: usize) {
        for (i, s) in self.sl.iter().enumerate() {
            let (a, b, d, x, y, o) = (s.quu, s.quv, s.qvv, s.cu, s.cv, i * NDIR);
            for j in (0..NDIR).step_by(step) {
                let (c, sn) = (self.cs[j], self.sn[j]);
                let (pu, pv) = (a * c + b * sn, b * c + d * sn);
                let h = (pu * c + pv * sn).sqrt();
                self.hu[o + j] = x + pu / h;
                self.hv[o + j] = y + pv / h;
                self.hh[o + j] = x * c + y * sn + h;
            }
        }
    }

    /// Front surface depth of the parts not in `skip` at a screen point.
    pub fn depth_at(&self, u: f64, vv: f64, skip: u32) -> f64 {
        let mut best = -1e9;
        for s in &self.sl {
            if skip >> s.part & 1 != 0 {
                continue;
            }
            let (x, y) = (u - s.cu, vv - s.cv);
            if x * x + y * y > s.r2 {
                continue;
            }
            let m = 1.0 - (x * x * s.ia + 2.0 * x * y * s.ib + y * y * s.ic);
            if m <= 0.0 {
                continue;
            }
            let w = s.cw + s.gu * x + s.gv * y + (m * s.sg).sqrt();
            if w > best {
                best = w;
            }
        }
        best
    }
}

use std::f64::consts::PI;
