//! The designer coat details of the styled coats, clipped inside the cat (`drawDesignerCoat`, `rig.js:986-1233`), and the
//! collar bell (`drawCollar`, `rig.js:1236-1292`).

use super::canvas::{Cx, Grad};
use super::coat::{Coat, Col};
use super::face::decal;
use super::math::*;
use super::skeleton::*;
use super::volumes::*;
use crate::contract::Pose;

const TRANSPARENT_WHITE: Col = Col::rgba(255, 255, 255, 0);
const TRANSPARENT_BLACK: Col = Col::rgba(0, 0, 0, 0);

fn hex(s: &str) -> Col {
    Col::parse(s)
}

struct Dc<'a> {
    rig: &'a Rig,
    sk: &'a Skel,
    pose: &'a Pose,
    coat: &'a Coat,
}

impl Dc<'_> {
    fn blob(&self, cx: &mut Cx, p: V, rx: f64, ry: f64, col: Col, alpha: f64) {
        let q = project(p);
        cx.save();
        cx.alpha = alpha;
        cx.begin_path();
        cx.ellipse(q.x, q.y, rx, ry, 0.0);
        cx.fill(col);
        cx.restore();
    }
    fn ear_tip(&self, cx: &mut Cx, side: f64, pitch: f64, splay: f64, col: Col, frac: f64) {
        let tip = ear_point(self.coat, side, pitch, splay, 0.0);
        let mid = ear_point(self.coat, side, pitch, splay, EAR_H * frac);
        let sk = self.sk;
        let p_tip = project(sk.hp(tip.x, tip.y, tip.z));
        let p_l = project(sk.hp(mid.x - mid.hw * 1.15, mid.y, mid.z));
        let p_r = project(sk.hp(mid.x + mid.hw * 1.15, mid.y, mid.z));
        cx.begin_path();
        cx.move_to(p_tip.x, p_tip.y);
        cx.line_to(p_l.x, p_l.y);
        cx.line_to(p_r.x, p_r.y);
        cx.close_path();
        cx.fill(col);
    }
    fn tail_range(&self, cx: &mut Cx, pts: Option<&Vec<V>>, i_start: f64, i_end: f64, col: Col, r_boost: f64) {
        let Some(pts) = pts else { return };
        cx.begin_path();
        let mut i = i_start;
        while i <= i_end {
            let j = (TAIL_N - 1).min(i.floor() as usize);
            let p = project(lerp_v(pts[j], pts[j + 1], i - j as f64));
            if self.rig.depth_at(p.x, p.y, 1 << TAIL) <= p.depth + 2.2 {
                let rr = tail_r(self.coat, i.min(TAIL_N as f64)) + r_boost;
                cx.move_to(p.x + rr, p.y);
                cx.arc(p.x, p.y, rr, 0.0, TAU);
            }
            i += 0.45;
        }
        cx.fill(col);
    }
    fn paws(&self, cx: &mut Cx, col: Col, r: f64) {
        for (li, l) in self.sk.legs.iter().enumerate() {
            let skip = 1u32 << (1 + li);
            let q1 = project(l.foot);
            if self.rig.depth_at(q1.x, q1.y, skip) <= q1.depth + 2.6 {
                self.blob(cx, l.foot, r, r * 0.85, col, 1.0);
            }
            let t_pt = lerp_v(l.foot, l.toe, 0.55);
            let q2 = project(t_pt);
            if self.rig.depth_at(q2.x, q2.y, skip) <= q2.depth + 2.6 {
                self.blob(cx, t_pt, r * 0.85, r * 0.72, col, 1.0);
            }
        }
    }
    fn skull_patch(&self, cx: &mut Cx, az: f64, el: f64, rx: f64, ry: f64, col: Col, alpha: f64) {
        let d = decal(self.rig, self.sk, self.coat, az, el, 3.5);
        let c = d(0.0, 0.0);
        if c.f < -0.15 {
            return;
        }
        let pts: Vec<_> = (0..18).map(|i| i as f64 / 18.0 * TAU).map(|a| d(a.cos() * rx, a.sin() * ry)).filter(|p| p.f > -0.1).collect();
        if pts.len() < 4 {
            return;
        }
        cx.save();
        cx.alpha = alpha * smooth(c.f, -0.15, 0.2);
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
        cx.restore();
    }
    fn soft_glow(&self, cx: &mut Cx, p3: V, radius: f64, inner: Col, outer: Col) {
        let q = project(p3);
        let g = Grad { p0: (q.x, q.y, 1.0), p1: (q.x, q.y, radius), stops: vec![(0.0, inner), (1.0, outer)] };
        cx.begin_path();
        cx.arc(q.x, q.y, radius, 0.0, TAU);
        cx.fill_grad(&g);
    }
}

impl Rig {
    pub fn draw_designer(&self, cx: &mut Cx, sk: &Skel, pose: &Pose, hi: bool, coat: &Coat) {
        let dc = Dc { rig: self, sk, pose, coat };
        let hq = project(sk.head);
        let sq = project(sk.spine);
        // 1. soft spherical fur shading
        if coat.shade_top.is_some() || coat.shade_bot.is_some() {
            let g = Grad {
                p0: (hq.x - 10.0, hq.y - 16.0, 4.0),
                p1: ((hq.x + sq.x) * 0.5, (hq.y + sq.y) * 0.5 + 8.0, 72.0),
                stops: vec![(0.0, coat.shade_top.unwrap_or(TRANSPARENT_WHITE)), (0.55, TRANSPARENT_WHITE), (1.0, coat.shade_bot.unwrap_or(TRANSPARENT_BLACK))],
            };
            cx.fill_rect_grad(-130.0, -160.0, 260.0, 240.0, &g);
        }
        let k = sk;
        // 2. breed patterns
        match coat.pattern.as_deref() {
            Some("mochi") => self.mochi(cx, &dc),
            Some("kitsune") => {
                let acc = coat.accent.expect("kitsune accent");
                dc.ear_tip(cx, 1.0, pose.ear_l.pitch, pose.ear_l.splay, acc, 0.72);
                dc.ear_tip(cx, -1.0, pose.ear_r.pitch, pose.ear_r.splay, acc, 0.72);
                dc.tail_range(cx, Some(&k.tail), 5.2, 9.6, acc, 1.5);
                dc.tail_range(cx, k.twin_tail.as_ref(), 5.2, 9.6, acc, 1.5);
                dc.tail_range(cx, Some(&k.tail), 9.4, 12.0, hex("#FFFDF8"), 1.5);
                dc.tail_range(cx, k.twin_tail.as_ref(), 9.4, 12.0, hex("#FFFDF8"), 1.5);
                dc.paws(cx, hex("#E66660"), 5.6);
            }
            Some("tuxedo") => {
                let bib = coat.bib_col.expect("bibCol");
                dc.skull_patch(cx, 0.0, -0.34, 11.2, 6.2, bib, 0.96);
                dc.blob(cx, add(k.chest, nrm0(k.axes[2]), 10.0), 11.5, 13.5, bib, 0.96);
                dc.paws(cx, bib, 5.8);
            }
            Some("calico") => {
                let (a, b) = (coat.patch_a.expect("patchA"), coat.patch_b.expect("patchB"));
                dc.ear_tip(cx, 1.0, pose.ear_l.pitch, pose.ear_l.splay, a, 1.05);
                dc.ear_tip(cx, -1.0, pose.ear_r.pitch, pose.ear_r.splay, b, 1.05);
                dc.skull_patch(cx, 0.72, 0.72, 13.5, 10.5, a, 1.0);
                dc.skull_patch(cx, -0.78, 0.82, 11.5, 9.5, b, 1.0);
                dc.blob(cx, add(k.spine, k.back, 8.0), 14.0, 11.0, a, 1.0);
                dc.blob(cx, add(lerp_v(k.spine, k.pelvis, 0.7), k.back, 6.0), 12.5, 10.0, b, 1.0);
                dc.tail_range(cx, Some(&k.tail), 3.0, 9.5, a, 1.4);
                dc.tail_range(cx, Some(&k.tail), 8.5, 12.0, b, 1.4);
            }
            Some("ragdoll") => {
                let (pc, ps) = (coat.point_col.expect("pointCol"), coat.point_soft.expect("pointSoft"));
                dc.ear_tip(cx, 1.0, pose.ear_l.pitch, pose.ear_l.splay, pc, 1.08);
                dc.ear_tip(cx, -1.0, pose.ear_r.pitch, pose.ear_r.splay, pc, 1.08);
                dc.skull_patch(cx, 0.0, 0.04, 15.5, 10.5, ps, 0.92);
                dc.skull_patch(cx, 0.0, -0.08, 10.5, 7.2, pc, 0.72);
                dc.paws(cx, pc, 6.4);
                dc.tail_range(cx, Some(&k.tail), 4.5, 12.0, pc, 1.7);
            }
            Some("shorthair") => {
                let belly = coat.belly_col.expect("bellyCol");
                dc.blob(cx, add(k.chest, nrm0(k.axes[2]), 10.0), 14.0, 13.5, belly, 0.65);
                dc.skull_patch(cx, 0.0, -0.45, 10.5, 5.8, belly, 0.55);
                dc.tail_range(cx, Some(&k.tail), 8.5, 12.0, hex("#626F82"), 1.3);
            }
            Some("galaxy") => self.galaxy(cx, &dc),
            _ => {}
        }
        // 3. soft pink inner ears (hidden on folded ears or when facing away)
        let fold = coat.morph.as_ref().is_some_and(|m| m.ear_style == "fold");
        if let (Some(inner), false) = (coat.inner_ear, fold) {
            let hz = nrm0(k.axes[2]);
            let facing = hz.z * CE + hz.y * SE;
            if facing > 0.08 {
                cx.save();
                cx.alpha = smooth(facing, 0.08, 0.35) * 0.92;
                for (side, ep) in [(1.0, &pose.ear_l), (-1.0, &pose.ear_r)] {
                    let p0 = ear_point(coat, side, ep.pitch, ep.splay, 5.0);
                    let p1 = ear_point(coat, side, ep.pitch, ep.splay, 20.5);
                    let q_top = project(k.hp(p0.x, p0.y, p0.z + 2.4));
                    let q_in = project(k.hp(p1.x - side * p1.hw * 0.56, p1.y, p1.z + 3.0));
                    let q_out = project(k.hp(p1.x + side * p1.hw * 0.42, p1.y, p1.z + 2.2));
                    cx.begin_path();
                    cx.move_to(q_top.x, q_top.y);
                    cx.quad_to(q_out.x, q_out.y, (q_in.x + q_out.x) * 0.5, (q_in.y + q_out.y) * 0.5 + 1.5);
                    cx.quad_to(q_in.x, q_in.y, q_top.x, q_top.y);
                    cx.close_path();
                    cx.fill(inner);
                }
                cx.restore();
            }
        }
        // 4. neck-wrapped collar band, depth-tested and clipped inside the silhouette
        if let Some(collar) = coat.collar {
            let t_col = 0.36;
            let neck_c = bez(k.chest, k.neck_ctl, k.head, t_col);
            let neck_tan = nrm(sub(bez(k.chest, k.neck_ctl, k.head, t_col + 0.07), bez(k.chest, k.neck_ctl, k.head, t_col - 0.07)), v(0.0, 1.0, 0.0));
            let ruff_add = if coat.ruff() { 3.8 * (t_col * std::f64::consts::PI).sin() } else { 0.0 };
            let r_neck = mix(if k.rc != 0.0 { k.rc } else { 15.0 }, if k.rn != 0.0 { k.rn } else { 11.0 }, t_col.sqrt()) + ruff_add;
            let view = v(0.0, SE, CE);
            let e1 = nrm(add(view, neck_tan, -dot(view, neck_tan)), v(0.0, 0.0, 1.0));
            let e2 = cross(neck_tan, e1);
            cx.begin_path();
            let at = |kk: f64| {
                let a = kk * 1.85;
                let d = add(v(e1.x * a.cos(), e1.y * a.cos(), e1.z * a.cos()), e2, a.sin());
                super::stripes::Seg { p: add(neck_c, d, r_neck + 0.55), n: d, t: neck_tan }
            };
            self.band(cx, &at, 2.15, if hi { 24 } else { 16 }, 4.2, false);
            cx.fill(collar);
        }
    }

    fn mochi(&self, cx: &mut Cx, dc: &Dc) {
        let (sk, pose, k) = (dc.sk, dc.pose, dc.sk);
        let pink = hex("#F7B7C5");
        dc.ear_tip(cx, 1.0, pose.ear_l.pitch, pose.ear_l.splay, pink, 0.85);
        dc.ear_tip(cx, -1.0, pose.ear_r.pitch, pose.ear_r.splay, pink, 0.85);
        dc.tail_range(cx, Some(&sk.tail), 5.8, 12.0, hex("#F5AEBE"), 1.6);
        for (li, l) in sk.legs.iter().enumerate() {
            let q = project(l.foot);
            if self.depth_at(q.x, q.y, 1 << (1 + li)) <= q.depth + 2.6 {
                dc.soft_glow(cx, l.foot, 8.2, Col::rgba(247, 178, 196, (0.72f64 * 255.0).round() as u8), Col::rgba(247, 178, 196, 0));
            }
        }
        let back_facing = k.back.z * CE + k.back.y * SE;
        let bk = project(add(sk.spine, k.back, 12.0));
        if back_facing > 0.14 && self.depth_at(bk.x, bk.y, 1 << BODY) <= bk.depth + 2.0 {
            cx.save();
            cx.alpha = smooth(back_facing, 0.14, 0.42);
            cx.translate(bk.x, bk.y);
            for i in 0..5 {
                let a = i as f64 / 5.0 * TAU - std::f64::consts::PI / 2.0;
                cx.begin_path();
                cx.ellipse(a.cos() * 3.1, a.sin() * 2.5, 2.3, 1.5, a);
                cx.fill(hex("#F28AA4"));
            }
            cx.begin_path();
            cx.arc(0.0, 0.0, 1.35, 0.0, TAU);
            cx.fill(hex("#FFE49E"));
            cx.restore();
        }
    }

    fn galaxy(&self, cx: &mut Cx, dc: &Dc) {
        let sk = dc.sk;
        let a = |r: u8, g: u8, b: u8, al: f64| Col::rgba(r, g, b, (al * 255.0).round() as u8);
        dc.soft_glow(cx, add(sk.spine, sk.back, 5.0), 24.0, a(165, 98, 255, 0.58), a(165, 98, 255, 0.0));
        dc.soft_glow(cx, add(sk.pelvis, sk.back, 4.0), 20.0, a(72, 196, 255, 0.48), a(72, 196, 255, 0.0));
        dc.soft_glow(cx, sk.tail[8], 14.0, a(175, 105, 255, 0.55), a(175, 105, 255, 0.0));
        let stars = [add(sk.spine, sk.back, 9.0), add(lerp_v(sk.spine, sk.pelvis, 0.65), sk.back, 8.0), add(lerp_v(sk.spine, sk.chest, 0.55), sk.back, 7.0), sk.tail[5], sk.tail[9]];
        for (idx, p3) in stars.iter().enumerate() {
            let q = project(*p3);
            let r = if idx == 0 || idx == 3 { 2.7 } else { 1.7 };
            cx.begin_path();
            cx.move_to(q.x, q.y - r);
            cx.quad_to(q.x, q.y, q.x + r, q.y);
            cx.quad_to(q.x, q.y, q.x, q.y + r);
            cx.quad_to(q.x, q.y, q.x - r, q.y);
            cx.quad_to(q.x, q.y, q.x, q.y - r);
            cx.fill(hex("#FFE88A"));
        }
    }
}

impl Rig {
    /// The collar bell, depth-tested and anchored on the neck ring (`drawCollar`, `rig.js:1236-1292`).
    pub fn draw_collar(&self, cx: &mut Cx, sk: &Skel, coat: &Coat) {
        let (Some(_), Some(bell)) = (coat.collar, coat.bell) else { return };
        let t_col = 0.36;
        let neck_c = bez(sk.chest, sk.neck_ctl, sk.head, t_col);
        let neck_tan = nrm(sub(bez(sk.chest, sk.neck_ctl, sk.head, t_col + 0.07), bez(sk.chest, sk.neck_ctl, sk.head, t_col - 0.07)), v(0.0, 1.0, 0.0));
        let ruff_add = if coat.ruff() { 3.8 * (t_col * std::f64::consts::PI).sin() } else { 0.0 };
        let r_neck = mix(if sk.rc != 0.0 { sk.rc } else { 15.0 }, if sk.rn != 0.0 { sk.rn } else { 11.0 }, t_col.sqrt()) + ruff_add;
        // true throat normal: spine-front and head forward blended, so it works sitting and walking alike
        let throat = add(v(-sk.back.x, -sk.back.y, -sk.back.z), nrm0(sk.axes[2]), 0.72);
        let front_dir = nrm(add(throat, neck_tan, -dot(throat, neck_tan)), v(0.0, 0.0, 1.0));
        let facing = front_dir.z * CE + front_dir.y * SE;
        if facing < 0.16 {
            return;
        }
        let ring_pt = add(neck_c, front_dir, r_neck + 0.75);
        let bell3 = add(ring_pt, v(0.0, -1.0, 0.0), 1.8);
        let (rq, bq) = (project(ring_pt), project(bell3));
        if self.depth_at(rq.x, rq.y, 1 << BODY) > rq.depth + 3.8 || self.depth_at(bq.x, bq.y, 1 << BODY) > bq.depth + 2.8 {
            return;
        }
        let vis = smooth(facing, 0.16, 0.44);
        if vis <= 0.02 {
            return;
        }
        cx.save();
        cx.alpha = vis;
        let (bx, by, br) = (bq.x, bq.y, 3.6);
        for (r, col) in [(br + 0.8, hex("#5A3E0A")), (br, bell)] {
            cx.begin_path();
            cx.arc(bx, by, r, 0.0, TAU);
            cx.fill(col);
        }
        cx.begin_path();
        cx.move_to(bx - 1.5, by + 1.1);
        cx.line_to(bx + 1.5, by + 1.1);
        cx.stroke(Col::rgba(90, 62, 10, (0.65f64 * 255.0).round() as u8), 1.0);
        cx.begin_path();
        cx.arc(bx - 1.1, by - 1.1, 1.1, 0.0, TAU);
        cx.fill(Col::rgb(255, 255, 255));
        cx.restore();
    }
}
