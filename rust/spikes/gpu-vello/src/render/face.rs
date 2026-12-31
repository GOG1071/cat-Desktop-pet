//! Face decals: eyes, blush, nose, whiskers, forehead mark, mouth and the loading spinner (`rig.js:1294-1551`).

use super::canvas::Cx;
use super::coat::{Coat, Col};
use super::field::js_round;
use super::math::*;
use super::skeleton::*;
use super::volumes::*;
use crate::contract::Pose;
use std::f64::consts::PI;

const EYE_AZ: f64 = 0.485;
const EYE_EL: f64 = 0.12;
const EYE_R: f64 = 5.6;
const EYE_W: f64 = 1.5;
const SPIN_EL: f64 = 0.99;
const SPIN_R: f64 = 7.4;
const SPOKE_L: f64 = 5.4;
const SPOKE_W: f64 = 3.5;

/// A decal point: screen position, how much it faces the viewer (1 towards, < 0 hidden), and whether it is visible.
#[derive(Clone, Copy)]
pub struct Dp {
    pub u: f64,
    pub v: f64,
    pub f: f64,
    pub ok: bool,
}

/// `decal(sk, az, el, tol)`: f(a, b) -> screen point on the skull, offset a (cat's left) / b (up) units from the anchor.
pub fn decal<'a>(rig: &'a Rig, sk: &'a Skel, coat: &Coat, az: f64, el: f64, tol: f64) -> impl Fn(f64, f64) -> Dp + 'a {
    let s = skull_dims(coat);
    let a = sk.axes;
    let (dx, dy, dz) = (az.sin() * el.cos(), el.sin(), az.cos() * el.cos());
    let k = 1.0 / ((dx / s[0]).powi(2) + (dy / s[1]).powi(2) + (dz / s[2]).powi(2)).sqrt();
    let (px, py, pz) = (dx * k, dy * k, dz * k);
    let n = nrm0(v(px / (s[0] * s[0]), py / (s[1] * s[1]), pz / (s[2] * s[2])));
    let t = nrm(v(n.z, 0.0, -n.x), v(1.0, 0.0, 0.0));
    let b = cross(n, t);
    move |aa: f64, c: f64| {
        let (mut x, mut y, mut z) = (px + t.x * aa + b.x * c, py + t.y * aa + b.y * c, pz + t.z * aa + b.z * c);
        let m = 1.0 / ((x / s[0]).powi(2) + (y / s[1]).powi(2) + (z / s[2]).powi(2)).sqrt();
        x *= m;
        y *= m;
        z *= m;
        let (nx, ny, nz) = (x / (s[0] * s[0]), y / (s[1] * s[1]), z / (s[2] * s[2]));
        let nl = nx.hypot(ny).hypot(nz);
        let wy2 = a[0].y * nx + a[1].y * ny + a[2].y * nz;
        let wz = a[0].z * nx + a[1].z * ny + a[2].z * nz;
        let q = sk.hp(x, y, z);
        let f = (wy2 * SE + wz * CE) / nl / VIEW_HEAD;
        let (u, vv, w) = (q.x, q.z * SE - q.y * CE, q.z * CE + q.y * SE);
        Dp { u, v: vv, f, ok: f > 0.06 && rig.depth_at(u, vv, 1 << SKULL_P) < w + tol }
    }
}

fn stroke_decal(cx: &mut Cx, col: Col, pts: &[Dp], closed: bool, width: f64, min_w: f64) {
    let n = pts.len();
    let (mut f, mut c) = (0.0, 0usize);
    for p in pts.iter().filter(|p| p.ok) {
        f += p.f;
        c += 1;
    }
    if c < 2 {
        return;
    }
    let lw = min_w.max(width * (0.45 + 0.55 * clamp(f / c as f64 * 1.15, 0.0, 1.0)));
    cx.begin_path();
    if closed && c == n {
        for (i, p) in pts.iter().enumerate() {
            if i > 0 {
                cx.line_to(p.u, p.v);
            } else {
                cx.move_to(p.u, p.v);
            }
        }
        cx.close_path();
    } else {
        let mut s = 0;
        if closed {
            while pts[s].ok {
                s += 1;
            }
        }
        let mut pen = false;
        for i in 0..n {
            let p = pts[(s + i) % n];
            if p.ok {
                if pen {
                    cx.line_to(p.u, p.v);
                } else {
                    cx.move_to(p.u, p.v);
                }
                pen = true;
            } else {
                pen = false;
            }
        }
    }
    cx.stroke(col, lw);
}

fn polygon(cx: &mut Cx, pts: &[Dp], col: Col) {
    cx.begin_path();
    for (i, p) in pts.iter().enumerate() {
        if i > 0 {
            cx.line_to(p.u, p.v);
        } else {
            cx.move_to(p.u, p.v);
        }
    }
    cx.close_path();
    cx.fill(col);
}

impl Rig {
    pub fn draw_face(&self, cx: &mut Cx, sk: &Skel, pose: &Pose, scale: f64, hi: bool, coat: &Coat) {
        let e = &pose.eyes;
        let min_w = 0.95 / scale;
        let al0 = cx.alpha;
        let open = clamp(e.open, 0.0, 1.25);
        let (hap, diz) = (clamp(e.happy, 0.0, 1.0), clamp(e.dizzy, 0.0, 1.0));
        let dec = |az: f64, el: f64, tol: f64| decal(self, sk, coat, az, el, tol);

        // soft cheek blush (brightens when purring)
        if let Some(blush) = coat.blush {
            let purr_boost = 1.0 + 0.45 * clamp(pose.fx.purr, 0.0, 1.0);
            for side in [1.0, -1.0] {
                let b = dec(side * 0.72, -0.14, 1.0);
                let bc = b(0.0, 0.0);
                let face = smooth(bc.f, 0.08, 0.28);
                if face <= 0.0 || !bc.ok {
                    continue;
                }
                let pts: Vec<Dp> = (0..14).map(|i| i as f64 / 14.0 * TAU).map(|a| b(a.cos() * 4.8, a.sin() * 2.5)).filter(|p| p.ok).collect();
                if pts.len() > 4 {
                    cx.save();
                    cx.alpha = (al0 * face * purr_boost).min(1.0);
                    polygon(cx, &pts, blush);
                    cx.restore();
                }
            }
        }

        for side in [1.0f64, -1.0] {
            let (lx, ly) = (clamp(e.look_x, -1.0, 1.0), clamp(e.look_y, -1.0, 1.0));
            let d = dec(side * EYE_AZ + lx * 0.09, EYE_EL + ly * 0.09, 0.3);
            let face = smooth(d(0.0, 0.0).f, 0.08, 0.26);
            if face <= 0.0 {
                continue;
            }
            cx.alpha = al0 * face;
            let shut = hap.max(1.0 - smooth(open, 0.3, 0.55));
            let ink = if diz > 0.5 || shut > 0.5 { coat.lid } else { coat.eye };
            if diz > 0.5 {
                let n = if hi { 44usize } else { 30 };
                let (ph, r_out) = (e.phase * side, EYE_R + 0.5);
                let pts: Vec<Dp> = (0..=n)
                    .map(|i| {
                        let t = i as f64 / n as f64;
                        let (a, r) = (t * TAU * 2.15 + ph, r_out * (0.06 + 0.94 * t));
                        d(a.cos() * r * side, a.sin() * r)
                    })
                    .collect();
                stroke_decal(cx, ink, &pts, false, EYE_W * 0.92, min_w);
                continue;
            }
            // ring whose two halves can fold: lids down -> soft U; happy -> arch
            let base_r = if coat.styled { EYE_R * 1.14 } else { EYE_R };
            let r = base_r * mix(1.0, 0.75, diz * 2.0);
            let n = if hi { 40usize } else { 26 };
            let o = open.min(1.0);
            let mut top = if o > 0.12 { mix(0.3, 1.0, (o - 0.12) / 0.88) } else { mix(-0.5, 0.3, o / 0.12) };
            let mut bot = mix(-0.5, -1.0, (o / 0.3).min(1.0));
            let droop = 0.16 * smooth(o, 0.0, 0.3) * (1.0 - smooth(o, 0.45, 0.95)) * (1.0 - hap) * side;
            if open > 1.0 {
                top = open;
                bot = -open;
            }
            top = mix(top, 0.62, hap);
            bot = mix(bot, 0.62, hap);
            let shift = mix(mix(1.2, 0.0, o), -2.0, hap);
            let pts: Vec<Dp> = (0..n)
                .map(|i| {
                    let (a, s) = (i as f64 / n as f64 * TAU, (i as f64 / n as f64 * TAU).sin());
                    d(a.cos() * r * mix(1.0, 1.04, hap.max(1.0 - o)), shift + r * ((if s > 0.0 { top * s } else { -bot * s }) - (if s > 0.0 { droop * a.cos() * s } else { 0.0 })))
                })
                .collect();
            let seen: Vec<Dp> = pts.iter().copied().filter(|p| p.ok).collect();
            if coat.styled && shut <= 0.5 {
                // glossy layered eyes: iris -> lower glow -> slit pupil -> rim -> dual catchlights
                if seen.len() > 5 {
                    polygon(cx, &seen, coat.iris.unwrap_or(coat.eye));
                    if let Some(hi_c) = coat.iris_hi {
                        let hp: Vec<Dp> = (0..12).map(|i| i as f64 / 12.0 * TAU).map(|a| d(a.cos() * r * 0.55, shift - r * 0.36 + a.sin() * r * 0.28)).filter(|p| p.ok).collect();
                        if hp.len() > 3 {
                            polygon(cx, &hp, hi_c);
                        }
                    }
                    let pp: Vec<Dp> = (0..16).map(|i| i as f64 / 16.0 * TAU).map(|a| d(lx * 0.8 + a.cos() * r * 0.44, shift + ly * 0.6 + a.sin() * r * 0.62)).filter(|p| p.ok).collect();
                    if pp.len() > 4 {
                        polygon(cx, &pp, coat.pupil.unwrap_or(Col::parse("#141418")));
                    }
                }
                stroke_decal(cx, ink, &pts, true, EYE_W * 0.9, min_w);
                let (c1, c2) = (d(r * 0.32, shift + r * 0.34), d(-r * 0.28, shift - r * 0.32));
                let white = Col::rgb(255, 255, 255);
                if c1.ok {
                    cx.begin_path();
                    cx.arc(c1.u, c1.v, (1.0f64).max(2.05 * c1.f), 0.0, TAU);
                    cx.fill(white);
                }
                if c2.ok {
                    cx.begin_path();
                    cx.arc(c2.u, c2.v, (0.65f64).max(1.05 * c2.f), 0.0, TAU);
                    cx.fill(white);
                }
            } else {
                if let (Some(pupil), true) = (coat.pupil, shut <= 0.5) {
                    if seen.len() > 5 {
                        polygon(cx, &seen, pupil);
                    }
                }
                stroke_decal(cx, ink, &pts, true, EYE_W * mix(1.0, 1.15, hap), min_w);
            }
        }
        cx.alpha = al0;

        // tiny triangular nose + ':3' smile (when the mouth is not wide open)
        let mo = clamp(pose.mouth.open, 0.0, 1.15);
        if let Some(nose) = coat.nose {
            let nd = dec(0.0, -0.15, 0.8);
            let nc = nd(0.0, 0.0);
            let nface = smooth(nc.f, 0.08, 0.28);
            if nface > 0.0 && nc.ok {
                cx.save();
                cx.alpha = al0 * nface;
                let tri: Vec<Dp> = [nd(-2.1, 0.9), nd(2.1, 0.9), nd(0.0, -1.45)].into_iter().filter(|q| q.ok).collect();
                if tri.len() == 3 {
                    polygon(cx, &tri, nose);
                }
                if mo <= 0.06 {
                    let ink = coat.mouth_line.unwrap_or(coat.lid);
                    stroke_decal(cx, ink, &[nd(0.0, -1.4), nd(1.4, -3.2), nd(3.4, -3.0), nd(4.4, -1.7)], false, 1.15, min_w);
                    stroke_decal(cx, ink, &[nd(0.0, -1.4), nd(-1.4, -3.2), nd(-3.4, -3.0), nd(-4.4, -1.7)], false, 1.15, min_w);
                }
                cx.restore();
            }
        }

        // delicate whiskers on the cheeks
        if let Some(wh) = coat.whiskers {
            cx.save();
            for side in [1.0, -1.0] {
                let wd = dec(side * 0.96, -0.18, 1.5);
                let wface = smooth(wd(0.0, 0.0).f, 0.05, 0.3);
                if wface <= 0.0 {
                    continue;
                }
                cx.alpha = al0 * wface;
                stroke_decal(cx, wh, &[wd(side * -1.2, 1.4), wd(side * 4.5, 2.2)], false, 0.95, min_w * 0.8);
                stroke_decal(cx, wh, &[wd(side * -1.2, -0.8), wd(side * 4.8, -1.4)], false, 0.95, min_w * 0.8);
            }
            cx.restore();
        }

        // golden crescent moon (Galaxy) or crimson shrine mark (Kitsune) on the forehead
        if coat.moon.is_some() || coat.shrine_mark.is_some() {
            let sp_a = clamp(pose.spinner.alpha, 0.0, 1.0);
            let m = dec(0.0, 0.62, 1.2);
            let mc = m(0.0, 0.0);
            let mface = smooth(mc.f, 0.12, 0.35) * (1.0 - sp_a);
            if mface > 0.02 && mc.ok {
                cx.save();
                cx.alpha = al0 * mface;
                if let Some(moon) = coat.moon {
                    let arc: Vec<Dp> = (0..=10)
                        .map(|i| {
                            let a = mix(-0.15 * PI, 1.15 * PI, i as f64 / 10.0);
                            m(a.cos() * 3.4, -a.sin() * 3.0)
                        })
                        .collect();
                    stroke_decal(cx, moon, &arc, false, 2.1, min_w);
                }
                if let Some(sm) = coat.shrine_mark {
                    let q: Vec<Dp> = [m(0.0, 3.6), m(2.2, 0.0), m(0.0, -3.6), m(-2.2, 0.0)].into_iter().filter(|q| q.ok).collect();
                    if q.len() == 4 {
                        polygon(cx, &q, sm);
                    }
                }
                cx.restore();
            }
        }

        if mo > 0.03 {
            self.mouth(cx, sk, coat, mo, al0, hi);
        }
        self.spinner(cx, sk, pose, coat);
    }

    /// Mouth: wide open, tongue, two small fangs.
    fn mouth(&self, cx: &mut Cx, sk: &Skel, coat: &Coat, mo: f64, al0: f64, hi: bool) {
        let d = decal(self, sk, coat, 0.0, -0.3, 0.6);
        let face = smooth(d(0.0, 0.0).f, 0.06, 0.24);
        let w = mix(2.8, 8.0, mo.min(1.0).sqrt());
        let h = 12.5 * mo;
        let shape = |cx: &mut Cx, list: Vec<(f64, f64)>, col: Col| {
            let s: Vec<Dp> = list.iter().map(|q| d(q.0, q.1)).filter(|q| q.ok).collect();
            if s.len() >= 3 {
                polygon(cx, &s, col);
            }
        };
        let top = 3.2;
        let rim = |a: f64, k: f64| -> (f64, f64) {
            let s = a.sin();
            (a.cos() * w * k * if s < 0.0 { 1.0 - 0.1 * s * s } else { 1.0 }, top - 1.6 * mo + s * (if s > 0.0 { 2.2 * mo } else { h }) * k)
        };
        let n = if hi { 36usize } else { 22 };
        let all: Vec<f64> = (0..n).map(|i| i as f64 / n as f64 * TAU).collect();
        if face > 0.0 {
            cx.alpha = al0 * face;
            shape(cx, all.iter().map(|a| rim(*a, 1.0)).collect(), coat.mouth);
            let tongue = all
                .iter()
                .map(|a| {
                    let s = a.sin();
                    (a.cos() * w * 0.62, top - 1.6 * mo - h * 0.72 + s * h * if s > 0.0 { 0.26 } else { 0.2 })
                })
                .collect();
            shape(cx, tongue, Col::parse("#F2878C"));
            if mo > 0.35 {
                for s in [1.0, -1.0] {
                    shape(cx, vec![(s * w * 0.74, top - 0.5 * mo), (s * w * 0.34, top + 0.3 * mo), (s * w * 0.52, top - 4.2 * mo)], Col::rgb(255, 255, 255));
                }
            }
            cx.alpha = al0;
        }
    }

    /// Loading spinner on the forehead.
    fn spinner(&self, cx: &mut Cx, sk: &Skel, pose: &Pose, coat: &Coat) {
        let sp = &pose.spinner;
        let al = clamp(sp.alpha, 0.0, 1.0) * smooth(sk.axes[2].y * SE + sk.axes[2].z * CE, -0.5, -0.15);
        if al <= 0.01 {
            return;
        }
        let d = decal(self, sk, coat, 0.0, SPIN_EL, 5.0);
        let (r_big, hl, r) = (SPIN_R, (SPOKE_L - SPOKE_W) / 2.0, SPOKE_W / 2.0);
        let lead = frac01(sp.phase);
        for k in 0..8 {
            let a = k as f64 / 8.0 * TAU;
            let (ca, sa) = (a.sin(), a.cos());
            let at = |m: f64, n: f64| d(-(ca * m) - sa * n, sa * m - ca * n);
            let c = at(r_big, 0.0);
            let vis = if c.ok { smooth(c.f, 0.16, 0.42) } else { 0.0 };
            if vis < 0.02 {
                continue;
            }
            let age = (((lead - k as f64 / 8.0) % 1.0) + 1.0) % 1.0;
            let g1 = smooth(age, 0.12, 0.98);
            let rgb: Vec<u8> = (0..3).map(|i| js_round(mix(coat.spin[0][i], coat.spin[1][i], g1)) as u8).collect();
            let col = Col::rgba(rgb[0], rgb[1], rgb[2], ((al * vis).clamp(0.0, 1.0) * 255.0).round() as u8);
            cx.begin_path();
            for j in 0..14 {
                let h = if j < 7 { 1.0 } else { -1.0 };
                let b = (j % 7) as f64 / 6.0 * PI - PI / 2.0 + if h < 0.0 { PI } else { 0.0 };
                let p = at(r_big + h * hl + b.cos() * r, b.sin() * r);
                if j > 0 {
                    cx.line_to(p.u, p.v);
                } else {
                    cx.move_to(p.u, p.v);
                }
            }
            cx.close_path();
            cx.fill(col);
        }
    }
}
