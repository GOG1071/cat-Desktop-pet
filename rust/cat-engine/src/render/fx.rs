//! Effects (stars, zzz, hearts, purr arcs, impact bursts, the MEOW bubble: `rig.js:1553-1682`) and the bones overlay
//! (`drawBones`, `rig.js:1685-1698`).

use super::canvas::Cx;
use super::coat::Col;
use super::math::*;
use super::skeleton::Skel;
use crate::contract::Pose;
use std::f64::consts::PI;

const INK: Col = Col::rgb(5, 5, 5);
const STICKER: Col = Col::rgb(0xF6, 0xF6, 0xF3);
const AMBER: Col = Col::rgb(0xEA, 0xB7, 0x3C);
const GREY: Col = Col::rgb(0x8d, 0x8d, 0x8d);
const WHITE: Col = Col::rgb(255, 255, 255);

/// `LETTERS`: width, then strokes, in a box 10 high (rig.js:1563).
fn letter(c: char) -> (f64, Vec<Vec<(f64, f64)>>) {
    match c {
        'M' => (10.6, vec![vec![(0.2, 10.3), (0.9, 0.1), (4.7, 6.6), (8.5, -0.3), (9.5, 10.0)]]),
        'E' => (6.6, vec![vec![(6.3, 0.2), (0.5, 0.0), (0.0, 9.8), (6.6, 10.1)], vec![(-0.3, 5.1), (5.3, 4.6)]]),
        'O' => (9.4, vec![vec![(5.4, -0.2), (1.5, 0.9), (-0.1, 5.2), (1.8, 9.4), (5.2, 10.1), (8.8, 8.0), (9.3, 4.0), (7.3, 0.6), (4.0, 0.1)]]),
        'W' => (12.0, vec![vec![(0.0, -0.2), (2.8, 10.1), (6.0, 2.6), (8.9, 9.8), (12.1, -0.6)]]),
        '!' => (1.2, vec![vec![(0.9, -0.9), (0.4, 6.3)], vec![(0.1, 9.7), (0.4, 10.0)]]),
        _ => unreachable!("no letter {c}"),
    }
}
const TILT: [(f64, f64); 5] = [(-7.0, 0.7), (4.0, -0.8), (-3.0, 0.5), (6.0, -0.3), (9.0, -0.9)];
/// Fixed noise, -1..1.
fn pen(n: f64) -> f64 {
    let s = (n * 127.1 + 3.7).sin() * 43758.5453;
    (s - s.floor()) * 2.0 - 1.0
}

/// An off-white halo, then the mark.
fn sticker(cx: &mut Cx, path: &dyn Fn(&mut Cx), fill: Option<Col>, stroke: Option<Col>, w: f64) {
    path(cx);
    cx.stroke(STICKER, if stroke.is_some() { w } else { 0.0 } + 2.6);
    if let Some(f) = fill {
        path(cx);
        cx.fill(f);
    }
    if let Some(s) = stroke {
        path(cx);
        cx.stroke(s, w);
    }
}

/// A pen line of uneven width, round at both ends.
fn ink_line(cx: &mut Cx, pts: &[(f64, f64)], wide: &dyn Fn(f64) -> f64) {
    let n = pts.len();
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for (i, q) in pts.iter().enumerate() {
        let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]);
        let ll = match (b.0 - a.0).hypot(b.1 - a.1) {
            x if x == 0.0 => 1.0,
            x => x,
        };
        let w = wide(i as f64 / (n - 1) as f64) / 2.0;
        let (u, v) = (-(b.1 - a.1) / ll * w, (b.0 - a.0) / ll * w);
        l.push((q.0 + u, q.1 + v));
        r.push((q.0 - u, q.1 - v));
    }
    r.reverse();
    cx.begin_path();
    for (i, q) in l.iter().chain(r.iter()).enumerate() {
        if i > 0 {
            cx.line_to(q.0, q.1);
        } else {
            cx.move_to(q.0, q.1);
        }
    }
    cx.close_path();
    cx.fill(INK);
    for (q, t) in [(pts[0], 0.0), (pts[n - 1], 1.0)] {
        cx.begin_path();
        cx.arc(q.0, q.1, wide(t) / 2.0, 0.0, TAU);
        cx.fill(INK);
    }
}

fn draw_bubble(cx: &mut Cx, sk: &Skel, pose: &Pose, base: f64, view: Option<[f64; 4]>) {
    let f = &pose.fx;
    let loud = clamp(f.loud, 0.0, 1.0);
    let e = clamp(f.meow, 0.0, 1.0);
    let word: Vec<char> = if loud > 0.5 { "MEOW!" } else { "MEOW" }.chars().collect();
    let gap = 3.1;
    let k = f.boil * 31.0;
    let s = mix(0.72, 1.0, loud) * mix(0.35, 1.0, e);
    let len = word.iter().fold(-gap, |a, c| a + letter(*c).0 + gap);
    let (w, h) = ((len / 2.0 + 10.5) * s, 13.6 * s);
    let hd = project(sk.head);
    let fw = clamp(sk.axes[2].x / VIEW_HEAD * 1.5, -1.0, 1.0);
    let (mut x, mut y) = (hd.x + fw * 24.0, hd.y - 53.5 - 4.0 * loud);
    if let Some(v) = view {
        // `rig.js:1580`: the bubble stays inside the view (cat-local px)
        x = clamp(x, v[0] + w + 5.0, v[2] - w - 5.0);
        y = clamp(y, v[1] + h + 4.5, v[3]);
    }
    let oval = |cxx: f64, cyy: f64, rx: f64, ry: f64, a: f64, n: f64, wob: f64| -> (f64, f64) {
        let (c, q) = (a.cos(), a.sin());
        let r = 1.0 + wob * ((2.0 * a + n).sin() * 0.5 + (3.0 * a + n * 1.7).sin() * 0.35 + (5.0 * a + n * 2.3).sin() * 0.18);
        let p = if rx > 9.0 * s { 0.86 } else { 1.0 };
        (cxx + c.signum() * c.abs().powf(p) * rx * r, cyy + q.signum() * q.abs().powf(p) * ry * r)
    };
    let ring = |cx: &mut Cx, cxx: f64, cyy: f64, rx: f64, ry: f64, n: f64, wob: f64, over: f64, wd: f64| {
        let at = |a: f64| oval(cxx, cyy, rx, ry, a, n, wob);
        let nn = if rx > 9.0 * s { 64usize } else { 24 };
        let a0 = -2.2;
        cx.begin_path();
        for i in 0..nn {
            let q = at(a0 + i as f64 / nn as f64 * TAU);
            if i > 0 {
                cx.line_to(q.0, q.1);
            } else {
                cx.move_to(q.0, q.1);
            }
        }
        cx.close_path();
        cx.fill(WHITE);
        let pts: Vec<(f64, f64)> = (0..=nn)
            .map(|i| {
                let t = i as f64 / nn as f64;
                let q = at(a0 + t * (TAU + over));
                let out = 1.0 + wob * 1.5 * (smooth(t, 0.8, 1.0) - smooth(1.0 - t, 0.86, 1.0) * 0.5);
                (cxx + (q.0 - cxx) * out, cyy + (q.1 - cyy) * out)
            })
            .collect();
        if rx < 9.0 * s {
            cx.stroke(WHITE, wd + 3.0 * s);
        }
        ink_line(cx, &pts, &|t| wd * (0.8 + 0.3 * (t * 9.0 + n).sin() * (t * 4.0 + 1.0).sin()) * (0.45 + 0.55 * smooth(t.min(1.0 - t), 0.0, 0.09)));
    };
    cx.alpha = base * smooth(e, 0.05, 0.4);
    let tx = hd.x + fw * 5.0;
    let bx = x + clamp((tx - x) * 0.55, -w * 0.62, w * 0.62);
    let under = h * (1.0 - ((bx - x) / w).powi(2)).sqrt() + 1.2 * s;
    let sx = clamp(tx - bx, -8.0, 8.0) * s;
    ring(cx, bx + sx * 0.35, y + under + 4.6 * s, 3.9 * s, 3.0 * s, 1.3 + k, 0.1, 0.4, 1.7 * s);
    ring(cx, bx + sx, y + under + 11.2 * s, 2.2 * s, 1.8 * s, 4.1 + k, 0.1, 0.4, 1.4 * s);
    ring(cx, x, y, w, h, 0.6 + k * 0.4, 0.045, 0.3, 3.0 * s);
    let mut u = x - len / 2.0 * s;
    for (i, ch) in word.iter().enumerate() {
        let (wd, strokes) = letter(*ch);
        let t = (TILT[i].0 + 1.6 * pen(i as f64 + k)) * PI / 180.0;
        let (c, q) = (t.cos(), t.sin());
        for (m, l) in strokes.iter().enumerate() {
            let p: Vec<(f64, f64)> = l
                .iter()
                .enumerate()
                .map(|(z, (a, b))| {
                    let vv = (i * 40 + m * 9 + z) as f64 + k;
                    let (xx, yy) = ((a - wd / 2.0 + pen(vv) * 0.32) * s, (b - 5.0 + pen(vv + 0.5) * 0.32) * s);
                    (u + wd / 2.0 * s + xx * c - yy * q, y + TILT[i].1 * s + xx * q + yy * c)
                })
                .collect();
            cx.begin_path();
            cx.move_to(p[0].0, p[0].1);
            for z in 1..p.len() {
                let (a, b) = (p[z - 1], p[z]);
                if *ch == 'O' {
                    match p.get(z + 1) {
                        Some(nx) => cx.quad_to(b.0, b.1, (b.0 + nx.0) / 2.0, (b.1 + nx.1) / 2.0),
                        None => cx.line_to(b.0, b.1),
                    }
                } else {
                    let g = 0.045 * pen((i * 7 + m * 3 + z) as f64);
                    cx.quad_to((a.0 + b.0) / 2.0 - (b.1 - a.1) * g, (a.1 + b.1) / 2.0 + (b.0 - a.0) * g, b.0, b.1);
                }
            }
            cx.stroke(INK, (2.45 + 0.35 * pen((i * 3 + m) as f64)) * s);
        }
        u += (wd + gap) * s;
    }
}

/// Which layer of the effects to draw: behind the cat, or in front of it.
#[derive(Clone, Copy, PartialEq)]
pub enum Layer {
    Back,
    Front,
}

/// `view` is the clamp box of the MEOW bubble in cat-local px (front layer only), as `rig.js:1723` passes it.
pub fn draw_fx(cx: &mut Cx, pose: &Pose, layer: Layer, sk: &Skel, view: Option<[f64; 4]>) {
    let f = &pose.fx;
    if !(f.zzz > 0.01 || f.hearts > 0.01 || f.stars > 0.01 || f.impact_l > 0.01 || f.impact_r > 0.01 || f.purr > 0.01 || f.meow > 0.01) {
        return;
    }
    let ph = frac01(f.phase);
    let (front, back_l) = (layer != Layer::Back, layer != Layer::Front);
    cx.save();
    let h = project(sk.head);
    let base = cx.alpha;
    if f.stars > 0.01 {
        let (n, r_big, cy) = (5usize, 24.0 * (0.7 + 0.3 * f.stars), sk.head.y + 40.0);
        let mut l: Vec<V> = (0..n)
            .map(|i| {
                let a = (i as f64 / n as f64 + ph) * TAU;
                v(sk.head.x + a.cos() * r_big, cy + 1.5 * (a * 2.0).sin(), sk.head.z + a.sin() * r_big)
            })
            .collect();
        l.sort_by(|a, b| a.z.partial_cmp(&b.z).unwrap_or(std::cmp::Ordering::Equal));
        for p in l {
            let is_b = p.z < sk.head.z;
            if if is_b { !back_l } else { !front } {
                continue;
            }
            let q = project(p);
            let r = 4.1 * (0.85 + 0.15 * (p.z - sk.head.z) / r_big) * mix(0.4, 1.0, f.stars);
            cx.alpha = base * clamp(f.stars * 1.5, 0.0, 1.0);
            sticker(
                cx,
                &|cx: &mut Cx| {
                    cx.begin_path();
                    for k in 0..10 {
                        let a = -PI / 2.0 + k as f64 * PI / 5.0;
                        let m = if k & 1 == 1 { r * 0.52 } else { r };
                        if k > 0 {
                            cx.line_to(q.x + a.cos() * m, q.y + a.sin() * m);
                        } else {
                            cx.move_to(q.x + a.cos() * m, q.y + a.sin() * m);
                        }
                    }
                    cx.close_path();
                },
                Some(AMBER),
                None,
                0.0,
            );
        }
    }
    if front && f.zzz > 0.01 {
        for i in 0..3 {
            let t = (ph + i as f64 / 3.0) % 1.0;
            let a = smooth(t, 0.0, 0.18) * (1.0 - smooth(t, 0.72, 1.0)) * f.zzz;
            if a < 0.02 {
                continue;
            }
            let s = mix(2.4, 5.4, t);
            let (x, y, r) = (h.x + 17.0 + t * 17.0 + (t * 7.0).sin() * 2.2, h.y - 20.0 - t * 30.0, -0.14 + 0.1 * (t * 6.0).sin());
            cx.alpha = base * a;
            cx.save();
            cx.translate(x, y);
            cx.rotate(r);
            sticker(
                cx,
                &|cx: &mut Cx| {
                    cx.begin_path();
                    cx.move_to(-s * 0.8, -s);
                    cx.line_to(s * 0.8, -s);
                    cx.line_to(-s * 0.8, s);
                    cx.line_to(s * 0.8, s);
                },
                None,
                Some(Col::parse("#3a3a3a")),
                mix(1.5, 2.2, t),
            );
            cx.restore();
        }
    }
    if front && f.hearts > 0.01 {
        for i in 0..3 {
            let t = (ph + i as f64 / 3.0) % 1.0;
            let a = smooth(t, 0.0, 0.15) * (1.0 - smooth(t, 0.7, 1.0)) * f.hearts;
            if a < 0.02 {
                continue;
            }
            let sd = if i == 1 { -1.0 } else { 1.0 };
            let s = mix(2.6, 4.8, smooth(t, 0.0, 0.5));
            let (x, y) = (h.x + sd * (22.0 + 9.0 * t + 2.5 * (t * 9.0 + i as f64).sin()), h.y - 14.0 - t * 32.0);
            cx.alpha = base * a;
            cx.save();
            cx.translate(x, y);
            cx.rotate(0.16 * (t * 8.0 + i as f64).sin());
            cx.scale(s, s);
            cx.begin_path();
            cx.move_to(0.0, 1.0);
            cx.cubic_to(-1.5, -0.05, -1.15, -1.15, -0.5, -1.05);
            cx.cubic_to(-0.2, -1.0, 0.0, -0.75, 0.0, -0.5);
            cx.cubic_to(0.0, -0.75, 0.2, -1.0, 0.5, -1.05);
            cx.cubic_to(1.15, -1.15, 1.5, -0.05, 0.0, 1.0);
            cx.close_path();
            cx.stroke(STICKER, 2.6 / s);
            cx.fill(AMBER);
            cx.restore();
        }
    }
    if front && f.meow > 0.01 {
        draw_bubble(cx, sk, pose, base, view);
    }
    if back_l && f.purr > 0.01 {
        // little vibration arcs either side of the body
        let c = project(lerp_v(sk.chest, sk.head, 0.15));
        let (pu, cu2) = (sk.pelvis.x, sk.chest.x);
        let e_l = (pu - 17.0).min(cu2 - 18.0).min(h.x - 24.0);
        let e_r = (pu + 17.0).max(cu2 + 18.0).max(h.x + 24.0);
        for sd in [-1.0f64, 1.0] {
            for i in 0..3 {
                let t = (ph * 2.0 + i as f64 / 3.0) % 1.0;
                let r = 29.0 + t * 11.0;
                let a = smooth(t, 0.0, 0.25) * (1.0 - smooth(t, 0.55, 1.0)) * f.purr;
                if a < 0.02 {
                    continue;
                }
                cx.alpha = base * a;
                let w = 0.3;
                cx.begin_path();
                if sd > 0.0 {
                    cx.arc(e_r - 24.0, c.y, r, -w, w);
                } else {
                    cx.arc(e_l + 24.0, c.y, r, PI - w, PI + w);
                }
                cx.stroke(GREY, 1.5);
            }
        }
    }
    // star-burst on the floor round the paw that struck; behind the cat when it strikes away from the viewer
    let fw = sk.f.dir(v(0.0, 0.0, 1.0));
    let (il, ir) = (f.impact_l, f.impact_r);
    let two = il > 0.01 && ir > 0.01;
    if if fw.z > 0.1 { front } else { back_l } {
        let burst: Vec<(f64, V)> = if two { vec![(il.max(ir), lerp_v(sk.legs[0].foot, sk.legs[1].foot, 0.5))] } else { vec![(il, sk.legs[0].foot), (ir, sk.legs[1].foot)] };
        for (s, p) in burst {
            if s < 0.01 {
                continue;
            }
            let fy = pose.root.y;
            let r0 = (if two { 17.0 } else { 11.0 }) + (1.0 - s) * 7.0;
            let l = (3.0 + 5.0 * s) * if two { 1.15 } else { 1.0 };
            let a0 = fw.x.atan2(fw.z);
            cx.alpha = base * clamp(s * 1.8, 0.0, 1.0);
            for pass in [0, 1] {
                cx.begin_path();
                for i in -2i32..=2 {
                    let a = a0 + i as f64 * 0.62;
                    let k = if i & 1 == 1 { 0.6 } else { 1.0 };
                    let (sx, cz) = (a.sin(), a.cos());
                    cx.move_to(p.x + sx * r0, (p.z + cz * r0) * SE - fy * CE);
                    cx.line_to(p.x + sx * (r0 + l * k), (p.z + cz * (r0 + l * k)) * SE - fy * CE);
                }
                if pass == 1 {
                    cx.stroke(Col::parse("#2b2b2b"), 2.0);
                } else {
                    cx.stroke(STICKER, 4.4);
                }
            }
        }
    }
    cx.restore();
}

/// Debug skeleton overlay (`drawBones`).
pub fn draw_bones(cx: &mut Cx, sk: &Skel, scale: f64) {
    let px = 1.0 / scale;
    let mut line = |list: &[V], col: &str| {
        let col = Col::parse(col);
        cx.begin_path();
        for (i, p) in list.iter().enumerate() {
            let q = project(*p);
            if i > 0 {
                cx.line_to(q.x, q.y);
            } else {
                cx.move_to(q.x, q.y);
            }
        }
        cx.stroke(col, (1.1f64).max(1.4 * px));
        for p in list {
            let q = project(*p);
            cx.begin_path();
            cx.arc(q.x, q.y, (1.15f64).max(1.5 * px), 0.0, TAU);
            cx.fill(WHITE);
            cx.stroke(col, (0.5f64).max(0.7 * px));
        }
    };
    let l = &sk.legs;
    line(&[sk.chest, l[0].hip, l[0].knee, l[0].paw, l[0].toe], "#33b5e5");
    line(&[sk.pelvis, l[2].hip, l[2].knee, l[2].paw, l[2].toe], "#33b5e5");
    line(&[sk.chest, l[1].hip, l[1].knee, l[1].paw, l[1].toe], "#ff5d73");
    line(&[sk.pelvis, l[3].hip, l[3].knee, l[3].paw, l[3].toe], "#ff5d73");
    let mut tail = vec![sk.pelvis];
    tail.extend(&sk.tail);
    line(&tail, "#b07cff");
    if let Some(t) = &sk.twin_tail {
        let mut tt = vec![sk.pelvis];
        tt.extend(t);
        line(&tt, "#ff7ad9");
    }
    line(&[sk.head, sk.ear_l.base, sk.ear_l.tip], "#5fd38d");
    line(&[sk.head, sk.ear_r.base, sk.ear_r.tip], "#5fd38d");
    line(&[sk.pelvis, sk.spine, sk.chest, sk.neck, sk.head], "#EAB73C");
}
