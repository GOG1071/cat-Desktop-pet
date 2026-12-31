//! Forward kinematics and two-bone IK: `rig.js:307-501` (`rootFrame`, `ik`, `solve`, `earPoint`).

use super::coat::Coat;
use super::math::*;
use crate::contract::Pose;

/// `DIM` (rig.js:26-33).
pub const SKULL: [f64; 3] = [26.0, 20.0, 21.5];
pub const THIGH: f64 = 11.5;
pub const SHIN: f64 = 11.0;
pub const UPPER: f64 = 10.5;
pub const FORE: f64 = 10.5;
pub const TAIL_N: usize = 12;
pub const TAIL_LEN: f64 = 52.0;
pub const TAIL_R0: f64 = 4.5;
pub const TAIL_R1: f64 = 1.7;
/// `EAR` (rig.js:465).
pub const EAR_TIP: [f64; 3] = [15.5, 41.0, -2.5];
pub const EAR_H: f64 = 25.0;

/// Skull ellipsoid radii of the coat (`skullDims`, rig.js:285).
pub fn skull_dims(coat: &Coat) -> [f64; 3] {
    match coat.morph.as_ref().and_then(|m| m.skull) {
        Some(m) => [SKULL[0] * m[0], SKULL[1] * m[1], SKULL[2] * m[2]],
        None => SKULL,
    }
}

/// Root transform of the pose (`rootFrame`, rig.js:308): squash, roll, pitch, yaw, offset.
#[derive(Clone, Copy)]
pub struct Frame {
    pub lift: f64,
    kx: f64,
    sq: f64,
    pv: f64,
    root: V,
    cy: f64,
    sy: f64,
    cp: f64,
    sp: f64,
    cr: f64,
    sr: f64,
}

impl Frame {
    pub fn new(r: &crate::contract::Root) -> Frame {
        let sq = clamp(r.squash, 0.4, 2.0);
        Frame {
            lift: 0.0,
            kx: 1.0 / sq.sqrt(),
            sq,
            pv: r.pivot_y,
            root: v(r.x, r.y, r.z),
            cy: r.yaw.cos(),
            sy: r.yaw.sin(),
            cp: r.pitch.cos(),
            sp: r.pitch.sin(),
            cr: r.roll.cos(),
            sr: r.roll.sin(),
        }
    }
    fn turn(&self, x: f64, y: f64, z: f64) -> V {
        let x1 = x * self.cr - y * self.sr;
        let y1 = x * self.sr + y * self.cr;
        let y2 = y1 * self.cp - z * self.sp;
        let z2 = y1 * self.sp + z * self.cp;
        v(x1 * self.cy + z2 * self.sy, y2, -x1 * self.sy + z2 * self.cy)
    }
    pub fn dir(&self, d: V) -> V {
        self.turn(d.x, d.y, d.z)
    }
    pub fn vec(&self, d: V) -> V {
        self.turn(d.x * self.kx, d.y * self.sq, d.z * self.kx)
    }
    pub fn pt(&self, p: V) -> V {
        let q = self.turn(p.x * self.kx, p.y * self.sq - self.pv, p.z * self.kx);
        v(q.x + self.root.x, q.y + self.pv + self.root.y + self.lift, q.z + self.root.z)
    }
}

pub fn ik(hip: V, target: V, mut l1: f64, mut l2: f64, pole: V) -> (V, V) {
    let mut d = sub(target, hip);
    let mut l = len(d);
    let reach = (l1 + l2) * 0.985;
    let mut paw = target;
    if l > reach {
        let s = (l / reach).min(1.7);
        l1 *= s;
        l2 *= s;
        if l > reach * 1.7 {
            paw = add(hip, d, reach * 1.7 / l);
            d = sub(paw, hip);
            l = reach * 1.7;
        }
    }
    let n = nrm(d, v(0.0, -1.0, 0.0));
    let lc = l.max((l1 - l2).abs() + 0.5);
    let mut p = add(pole, n, -dot(pole, n));
    if len(p) < 0.05 {
        p = add(v(0.0, 1.0, 0.0), n, -n.y);
    }
    p = nrm(p, v(0.0, 1.0, 0.0));
    let a = clamp((l1 * l1 - l2 * l2 + lc * lc) / (2.0 * lc), -l1, l1);
    let h = (l1 * l1 - a * a).max(0.0).sqrt();
    (add(add(hip, n, a), p, h), paw)
}

pub struct Leg {
    pub hip: V,
    pub knee: V,
    pub paw: V,
    pub foot: V,
    pub toe: V,
    pub dir: V,
    pub side: f64,
    pub front: bool,
}

pub struct EarJ {
    pub base: V,
    pub tip: V,
}

/// `sk` of `solve`, with the private block `sk._` flattened in.
pub struct Skel {
    pub root: V,
    pub pelvis: V,
    pub spine: V,
    pub chest: V,
    pub neck: V,
    pub head: V,
    pub ear_l: EarJ,
    pub ear_r: EarJ,
    /// legFL, legFR, legBL, legBR.
    pub legs: [Leg; 4],
    pub tail: Vec<V>,
    pub twin_tail: Option<Vec<V>>,
    pub axes: [V; 3],
    pub f: Frame,
    pub mid: V,
    pub neck_ctl: V,
    pub back: V,
    pub up: f64,
    pub sl: f64,
    pub rc: f64,
    pub rn: f64,
    pub chest_at: usize,
}

impl Skel {
    /// Point in skull space (`K.hp`).
    pub fn hp(&self, x: f64, y: f64, z: f64) -> V {
        let [hx, hy, hz] = self.axes;
        v(self.head.x + hx.x * x + hy.x * y + hz.x * z, self.head.y + hx.y * x + hy.y * y + hz.y * z, self.head.z + hx.z * x + hy.z * y + hz.z * z)
    }
}

/// Tail radius at segment `i` (`tr`, rig.js:399).
pub fn tail_r(coat: &Coat, i: f64) -> f64 {
    let k = clamp(i / TAIL_N as f64, 0.0, 1.0);
    match coat.morph.as_ref().map(|m| m.tail_style.as_str()).unwrap_or("normal") {
        "bobtail" => mix(5.5, 9.8, (k * PI_F * 0.82).sin()),
        "plume" => mix(5.0, 2.8, k) + 5.6 * (k.powf(0.8) * PI_F).sin(),
        "kitsune" => mix(4.6, 2.4, k) + 5.2 * (k.powf(0.78) * PI_F).sin(),
        "thick" => mix(6.2, 4.2, k.powf(0.9)),
        _ => mix(TAIL_R0, TAIL_R1, k.powf(0.9)),
    }
}
const PI_F: f64 = std::f64::consts::PI;

/// An ear point in skull space with the breed morph (`earPoint`, rig.js:468).
pub struct EarPt {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub hw: f64,
    pub th: f64,
    pub a: f64,
    pub b: f64,
}
fn leaf(d: f64, a: f64, p: f64) -> f64 {
    a * (1.0 - (1.0 - (d / 34.0).min(1.0)).powf(p)).powf(0.86)
}
pub fn ear_point(coat: &Coat, side: f64, pitch: f64, splay: f64, d: f64) -> EarPt {
    let (style, e_len) = coat.morph.as_ref().map(|m| (m.ear_style.as_str(), m.ear_len)).unwrap_or(("normal", 1.0));
    let (so, si, sth) = (1.0 + leaf(d, 10.4, 1.9), 1.0 + leaf(d, 12.5, 1.6), 1.0 + leaf(d, 9.5, 1.5));
    let w = smooth(-d, -34.0, -10.0);
    let u_tip = clamp(1.0 - d / EAR_H, 0.0, 1.0);
    let mut x = EAR_TIP[0] + (so - si) / 2.0;
    let mut y = 16.0 + (EAR_TIP[1] - 16.0 - d) * e_len;
    let mut z = EAR_TIP[2] + 0.06 * d;
    let mut hw = (so + si) / 2.0;
    let mut th = sth;
    match style {
        "fold" => {
            let bend = u_tip * u_tip;
            x += 6.2 * u_tip + 3.0 * bend;
            y -= 7.0 * u_tip + 12.5 * bend;
            z += 7.5 * bend;
            hw *= mix(0.95, 0.62, u_tip);
            th *= 0.92;
        }
        "fox" => {
            x += 2.2 * u_tip;
            hw *= mix(1.06, 0.72, u_tip);
        }
        "round" => {
            x += 1.6 * u_tip;
            hw *= mix(1.05, 1.25, u_tip);
            th *= 1.12;
        }
        _ => {}
    }
    let (px, py, pz) = (15.0, 13.0, -2.0);
    let (a, b) = (-pitch * w, -splay * w);
    let (mut dx, mut dy, mut dz) = (x - px, y - py, z - pz);
    let mut t = dy * a.cos() - dz * a.sin();
    dz = dy * a.sin() + dz * a.cos();
    dy = t;
    t = dx * b.cos() - dy * b.sin();
    dy = dx * b.sin() + dy * b.cos();
    dx = t;
    EarPt { x: side * (px + dx), y: py + dy, z: pz + dz, hw, th, a, b: side * b }
}

pub fn solve(pose: &Pose, coat: &Coat) -> Skel {
    let p = pose;
    let mut f = Frame::new(&p.root);
    let (pel, che) = (v(p.pelvis.x, p.pelvis.y, p.pelvis.z), v(p.chest.x, p.chest.y, p.chest.z));
    let sv = sub(che, pel);
    let (sd, sl) = (nrm0(sv), len(sv));
    let up = smooth(sd.y, 0.05, 0.85);
    let head2 = nrm0(v(sv.x, 0.0, sv.z.max(-6.0) + 9.0 + 6.0 * up));
    let lat = v(head2.z, 0.0, -head2.x);
    let place = |o: V, side: f64, l: f64, dn: f64, fw: f64, roll: f64| -> V {
        let (c, s, a, b) = (roll.cos(), roll.sin(), side * l, -dn);
        let (x, y) = (a * c - b * s, a * s + b * c);
        add(add(v(o.x, o.y + y, o.z), lat, x), head2, fw)
    };
    let mut back = v(-head2.x * up, 1.0 - up, -head2.z * up);
    back = nrm(add(back, sd, -dot(back, sd)), v(0.0, 1.0, 0.0));
    let arch = clamp(1.5 + (28.0 - sl) * 0.35, -2.0, 7.0);
    let mid = add(lerp_v(pel, che, 0.5), back, arch);
    let sink = 8.0 - (f.pt(pel).y - p.root.y).min(f.pt(che).y - p.root.y);
    f.lift = sink.max(0.0);

    // head frame
    let h = &p.head;
    let (cy, sy, cp, sp, cr, sr) = (h.yaw.cos(), h.yaw.sin(), h.pitch.cos(), h.pitch.sin(), h.roll.cos(), h.roll.sin());
    let hturn = |x: f64, y: f64, z: f64| -> V {
        let x1 = x * cr - y * sr;
        let y1 = x * sr + y * cr;
        let y2 = y1 * cp - z * sp;
        let z2 = y1 * sp + z * cp;
        v(x1 * cy + z2 * sy, y2, -x1 * sy + z2 * cy)
    };
    let hs = VIEW_HEAD;
    let (hx, hy, hz) = (f.vec(hturn(hs, 0.0, 0.0)), f.vec(hturn(0.0, hs, 0.0)), f.vec(hturn(0.0, 0.0, hs)));
    let mut head_c = f.pt(lerp_v(che, v(h.x, h.y, h.z), VIEW_HEAD_PULL));
    let s = skull_dims(coat);
    let h_drop = (hx.y * s[0]).hypot(hy.y * s[1]).hypot(hz.y * s[2]);
    head_c.y += (h_drop - (head_c.y - p.root.y)).max(0.0);

    // legs
    let mk = |side: f64, front: bool, t: &crate::contract::Leg| -> Leg {
        let hip = if front {
            place(che, side, 8.6, 5.0 + 1.0 * up, 1.0 + 9.5 * up, p.chest.roll)
        } else {
            place(pel, side, 9.2 + 2.0 * up, 5.0 - 4.0 * up, 2.5 * up, p.pelvis.roll)
        };
        let lift = smooth(t.y, 4.0, 16.0);
        let curl = clamp(t.curl, 0.0, 1.0);
        let flat = nrm0(add(v(0.1 * side, 0.0, 1.0), head2, 0.6));
        let ank0 = v(t.x, t.y + 4.6, t.z);
        let nd = nrm(sub(ank0, hip), v(0.0, -1.0, 0.0));
        let hinge = cross(nd, lat);
        let g = if front { -1.0 } else { 1.0 };
        let pole = add(add(v(hinge.x * g, hinge.y * g, hinge.z * g), if front { v(0.0, 1.0, 0.0) } else { head2 }, 0.7 * g * dot(nd, lat).powi(2)), lat, 0.28 * side);
        let (knee, paw) = if front { ik(hip, ank0, UPPER, FORE, pole) } else { ik(hip, ank0, THIGH, SHIN, pole) };
        let fd = nrm0(add(nrm(sub(paw, knee), v(0.0, -1.0, 0.0)), head2, if front { 0.9 } else { 0.0 }));
        let mut dir = nrm(lerp_v(flat, fd, lift * 0.85), flat);
        dir = nrm(lerp_v(dir, v(0.0, -1.0, -0.25), curl * 0.8), flat);
        let mut c = add(paw, dir, 1.8);
        c.y -= 0.2;
        Leg { hip: f.pt(hip), knee: f.pt(knee), paw: f.pt(paw), foot: f.pt(c), toe: f.pt(add(c, dir, 6.5)), dir, side, front }
    };
    let legs = [mk(1.0, true, &p.leg_fl), mk(-1.0, true, &p.leg_fr), mk(1.0, false, &p.leg_bl), mk(-1.0, false, &p.leg_br)];

    // tail
    let m = coat.morph.as_ref();
    let t_style = m.map(|m| m.tail_style.as_str()).unwrap_or("normal");
    let t = &p.tail;
    let n = TAIL_N;
    let seg = (TAIL_LEN * m.map(|m| m.tail_len).filter(|x| *x != 0.0).unwrap_or(1.0)) / n as f64;
    let chain = |side_bias: f64, phase_shift: f64, curl_extra: f64| -> Vec<V> {
        let mut d = v(-head2.x * t.lift.cos(), t.lift.sin(), -head2.z * t.lift.cos());
        let mut u = v(head2.x * t.lift.sin(), t.lift.cos(), head2.z * t.lift.sin());
        let yaxis = v(0.0, 1.0, 0.0);
        d = rot(d, yaxis, -(t.side + side_bias));
        u = rot(u, yaxis, -(t.side + side_bias));
        let mut pp = add(add(add(pel, sd, -9.0 - 1.0 * up), head2, -3.0 - 7.0 * up), back, 3.0 * (1.0 - up));
        if side_bias != 0.0 {
            pp = add(pp, lat, side_bias * 6.5);
        }
        d = f.dir(d);
        u = f.dir(u);
        let mut pts = vec![f.pt(pp)];
        let flr = p.root.y;
        let gnd = clamp(t.ground, 0.0, 1.0);
        if gnd != 0.0 {
            pts[0].y = pts[0].y.max(mix(pts[0].y, flr + tail_r(coat, 0.0), gnd));
        }
        let mut w_prev = 0.0;
        let fv = f.dir(rot(v(-head2.x, 0.0, -head2.z), yaxis, -(t.side + side_bias)));
        let l = fv.x.hypot(fv.z);
        let mut ph = if l > 0.05 { (fv.x / l, fv.z / l) } else { (0.0, 1.0) };
        for i in 1..=n {
            let s = cross(u, d);
            let k = i as f64 / n as f64;
            let w = t.wave * (t.phase + phase_shift - 3.6 * k).sin() * (0.15 + 0.85 * k);
            let bs = (t.curl_side + curl_extra) / n as f64 + (w - w_prev);
            let bu = t.curl_up / n as f64;
            w_prev = w;
            let d1 = nrm0(add(add(d, s, -clamp(bs, -1.2, 1.2).tan()), u, 0.0));
            let d2 = add(v(d1.x * bu.cos(), d1.y * bu.cos(), d1.z * bu.cos()), u, bu.sin());
            u = nrm0(add(u, d1, -bu.sin() / (0.2f64).max(bu.cos())));
            d = nrm0(d2);
            u = nrm0(add(u, d, -dot(u, d)));
            let a = pts[i - 1];
            let mut q = add(a, d, seg);
            let fy = flr + tail_r(coat, i as f64);
            if gnd != 0.0 && q.y < fy {
                let (q0, u0) = (q, u);
                let push = ((fy - q.y) / seg).min(1.0);
                let ny = mix(q.y, fy, gnd);
                let dy = clamp(ny - a.y, -seg, seg);
                let want = (0.05f64).max(seg * seg - dy * dy).sqrt();
                let kk = (0.45 - (d.x * ph.0 + d.z * ph.1)).max(0.0);
                let (mut hx2, mut hz2) = (d.x + ph.0 * kk, d.z + ph.1 * kk);
                let hl = hx2.hypot(hz2);
                hx2 /= hl;
                hz2 /= hl;
                q = v(a.x + hx2 * want, ny, a.z + hz2 * want);
                d = nrm0(sub(q, a));
                u = add(u, yaxis, 3.0 * push * gnd);
                u = nrm(add(u, d, -dot(u, d)), yaxis);
                if gnd < 1.0 {
                    q = lerp_v(q0, q, gnd);
                    d = nrm0(sub(q, a));
                    u = lerp_v(u0, u, gnd);
                    u = nrm(add(u, d, -dot(u, d)), u0);
                }
            }
            let l = d.x.hypot(d.z);
            let (x, z) = (ph.0 * (1.0 - l) + d.x, ph.1 * (1.0 - l) + d.z);
            let mm = x.hypot(z);
            let mm = if mm == 0.0 { 1.0 } else { mm };
            ph = (x / mm, z / mm);
            pts.push(q);
        }
        pts
    };
    let (tail, twin_tail) = if t_style == "kitsune" { (chain(0.42, 0.0, 0.52), Some(chain(-0.42, 1.55, -0.52))) } else { (chain(0.0, 0.0, 0.0), None) };

    let spine = f.pt(lerp_v(lerp_v(pel, che, 0.5), mid, 0.5));
    let neck_l = add(che, sd, 6.0);
    let neck = lerp_v(f.pt(neck_l), head_c, 0.45);
    let axes = [hx, hy, hz];
    let mut sk = Skel {
        root: v(p.root.x, p.root.y, p.root.z),
        pelvis: f.pt(pel),
        spine,
        chest: f.pt(che),
        neck,
        head: head_c,
        ear_l: EarJ { base: V::default(), tip: V::default() },
        ear_r: EarJ { base: V::default(), tip: V::default() },
        legs,
        tail,
        twin_tail,
        axes,
        f,
        mid: f.pt(mid),
        neck_ctl: f.pt(neck_l),
        back: f.dir(back),
        up,
        sl,
        rc: 15.0,
        rn: 11.0,
        chest_at: 0,
    };
    let ear = |sk: &Skel, side: f64, pitch: f64, splay: f64| -> EarJ {
        let (pt, bp) = (ear_point(coat, side, pitch, splay, 0.0), ear_point(coat, side, pitch, splay, EAR_H));
        EarJ { base: sk.hp(bp.x, bp.y, bp.z), tip: sk.hp(pt.x, pt.y, pt.z) }
    };
    sk.ear_l = ear(&sk, 1.0, p.ear_l.pitch, p.ear_l.splay);
    sk.ear_r = ear(&sk, -1.0, p.ear_r.pitch, p.ear_r.splay);
    sk
}
