//! The yarn ball (`yarn.draw`, `pet-app.js:307-376`, strands `:122-143`) and the click ripple (`drawRipple`, `:1036-1048`).

use super::canvas::Cx;
use super::coat::Col;
use super::math::*;
use crate::contract::{RippleView, YarnView};
use std::sync::OnceLock;

const GOLD: Col = Col::rgb(0xE9, 0xB5, 0x3A);
const DARK: Col = Col::rgb(0xB9, 0x87, 0x17);
const STICKER: Col = Col::rgb(0xF6, 0xF6, 0xF3);

/// The strand polylines on the unit sphere, built exactly like `makeYarn`.
fn strands() -> &'static Vec<Vec<[f64; 3]>> {
    static S: OnceLock<Vec<Vec<[f64; 3]>>> = OnceLock::new();
    S.get_or_init(|| {
        let mut out = Vec::new();
        for f in 0..3usize {
            for side in [1.0f64, -1.0] {
                for k in -2i32..=2 {
                    let axis = (f + 1) % 3;
                    let d = k as f64 * 0.27;
                    let q = (1.0 - d * d).sqrt();
                    let mut line = Vec::new();
                    for i in -9i32..=9 {
                        let a = (i as f64 / 9.0) * 0.86;
                        let mut p = [0.0; 3];
                        p[axis] = d;
                        p[f] = side * q * a.cos();
                        p[3 - f - axis] = q * a.sin();
                        if p[f].abs() >= p[axis].abs().max(p[3 - f - axis].abs()) - 0.03 {
                            line.push(p);
                        }
                    }
                    if line.len() > 1 {
                        out.push(line);
                    }
                }
            }
        }
        out
    })
}

/// The thread: a smooth curve through the ball centre and the tail points.
fn thread(cx: &mut Cx, pts: &[(f64, f64)]) {
    cx.begin_path();
    cx.move_to(pts[0].0, pts[0].1);
    for i in 1..pts.len().saturating_sub(1) {
        cx.quad_to(pts[i].0, pts[i].1, (pts[i].0 + pts[i + 1].0) / 2.0, (pts[i].1 + pts[i + 1].1) / 2.0);
    }
    let e = pts[pts.len() - 1];
    cx.line_to(e.0, e.1);
}

pub fn draw_yarn(cx: &mut Cx, y: &YarnView, outline: bool, shadow: bool) {
    let r = y.r;
    let o = (y.x, y.z * SE - (y.y + y.r) * CE);
    cx.save();
    if shadow {
        let (x, yy) = (y.x + r * 0.5 + y.y * 0.34, y.z * SE + r * 0.1 + y.y * 0.08);
        for i in 0..6 {
            let q = r * (1.22 - i as f64 * 0.12);
            cx.begin_path();
            cx.ellipse(x, yy, q, q * SE, 0.0);
            cx.fill(Col::rgba(0, 0, 0, 10));
        }
    }
    let mut pts = vec![(y.x, y.z * SE - 2.0)];
    pts.extend(y.tail.iter().map(|p| (p.0, p.1 * SE - 1.5)));
    if outline {
        thread(cx, &pts);
        cx.stroke(STICKER, r * 0.135 + 5.0);
        cx.begin_path();
        cx.arc(o.0, o.1, r + 3.4, 0.0, TAU);
        cx.fill(STICKER);
    }
    thread(cx, &pts);
    cx.stroke(GOLD, r * 0.135);
    cx.begin_path();
    cx.arc(o.0, o.1, r, 0.0, TAU);
    cx.fill(GOLD);
    cx.clip();
    let m = &y.m;
    cx.begin_path();
    for line in strands() {
        let mut on = false;
        for p in line {
            let x = m[0] * p[0] + m[1] * p[1] + m[2] * p[2];
            let yy = m[3] * p[0] + m[4] * p[1] + m[5] * p[2];
            let z = m[6] * p[0] + m[7] * p[1] + m[8] * p[2];
            if z * CE + yy * SE < 0.0 {
                on = false;
                continue;
            }
            let (sx, sy) = (o.0 + x * r, o.1 + (z * SE - yy * CE) * r);
            if on {
                cx.line_to(sx, sy);
            } else {
                cx.move_to(sx, sy);
            }
            on = true;
        }
    }
    cx.stroke(DARK, (1.3f64).max(r * 0.085));
    cx.restore();
}

pub fn draw_ripple(cx: &mut Cx, r: &RippleView) {
    let u = r.t / 0.48;
    let e = 1.0 - (1.0 - u).powi(3);
    let q = r.s * (8.0 + 30.0 * e);
    cx.begin_path();
    cx.ellipse(r.x, r.y, q, q * SE, 0.0);
    cx.fill(Col::rgba(0, 0, 0, ((0.06 * (1.0 - u)).clamp(0.0, 1.0) * 255.0).round() as u8));
    cx.stroke(Col::rgba(246, 246, 243, ((0.85 * (1.0 - u)).clamp(0.0, 1.0) * 255.0).round() as u8), 2.2 * (1.0 - u) + 0.5);
}

