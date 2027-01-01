//! Story pickups (contract C2): a gold coin and a faceted gem, drawn with the same canvas primitives as the yarn. No asset.
//! The drawing stays inside `pickup_box`, the damage box the host repaints for one pickup.

use super::canvas::{Cx, Grad};
use super::coat::Col;
use super::math::*;
use crate::contract::{PickupKind, PickupView};

/// The damage box `[x0, y0, x1, y1]` of a pickup in surface CSS px: the coin or gem (within `r` of the centre) and its
/// ground shadow (an ellipse under it).
pub fn pickup_box(p: &PickupView) -> [f64; 4] {
    [p.x - p.r * 1.5, p.y - p.r * 1.3, p.x + p.r * 1.5, p.y + p.r * 1.6]
}

/// The soft ground shadow the yarn uses when it rests: stacked dark ellipses, wider to narrower.
fn ground_shadow(cx: &mut Cx, p: &PickupView) {
    let (x, y) = (p.x, p.y + p.r * 1.05);
    for i in 0..5 {
        let q = p.r * (1.2 - i as f64 * 0.16);
        cx.begin_path();
        cx.ellipse(x, y, q, q * SE * 0.9, 0.0);
        cx.fill(Col::rgba(0, 0, 0, 12));
    }
}

/// A light source at the top left: the canvas has radial gradients only, so the "linear" look of the gem is a radial one
/// whose centre sits at the top left and whose radius reaches the far corner.
fn shine(r: f64, a: Col, b: Col) -> Grad {
    Grad { p0: (-0.35 * r, -0.4 * r, 0.0), p1: (-0.35 * r, -0.4 * r, r * 1.7), stops: vec![(0.0, a), (1.0, b)] }
}

fn draw_coin(cx: &mut Cx, r: f64, squash: f64) {
    cx.scale(squash, 1.0);
    cx.begin_path();
    cx.arc(0.0, 0.0, r * 0.96, 0.0, TAU);
    cx.fill_grad(&Grad { p0: (-0.3 * r, -0.3 * r, 0.0), p1: (0.0, 0.0, r), stops: vec![(0.0, Col::rgb(0xFF, 0xE2, 0x7A)), (1.0, Col::rgb(0xE0, 0xA1, 0x00))] });
    cx.begin_path();
    cx.arc(0.0, 0.0, r * 0.9, 0.0, TAU);
    cx.stroke(Col::rgb(0xA8, 0x72, 0x00), r * 0.14);
    cx.begin_path();
    cx.arc(0.0, 0.0, r * 0.6, 0.0, TAU);
    cx.stroke(Col::rgba(0xFF, 0xF1, 0xB0, 200), r * 0.07);
}

fn draw_gem(cx: &mut Cx, r: f64, squash: f64) {
    cx.scale(squash, 1.0);
    // a six-point diamond: top, upper right, lower right, bottom, lower left, upper left
    let v = [(0.0, -0.95), (0.78, -0.4), (0.78, 0.35), (0.0, 0.95), (-0.78, 0.35), (-0.78, -0.4)].map(|(x, y)| (x * r, y * r));
    cx.begin_path();
    cx.move_to(v[0].0, v[0].1);
    for q in &v[1..] {
        cx.line_to(q.0, q.1);
    }
    cx.close_path();
    cx.fill_grad(&shine(r, Col::rgb(0x7F, 0xE3, 0xFF), Col::rgb(0x2E, 0x7B, 0xEA)));
    // facet edges
    cx.begin_path();
    for (a, b) in [(1, 5), (0, 2), (0, 4)] {
        cx.move_to(v[a].0, v[a].1);
        cx.line_to(v[b].0, v[b].1);
    }
    cx.stroke(Col::rgba(255, 255, 255, 70), (r * 0.05).max(0.6));
    cx.begin_path();
    cx.move_to(v[0].0, v[0].1);
    for q in &v[1..] {
        cx.line_to(q.0, q.1);
    }
    cx.close_path();
    cx.stroke(Col::rgb(0x1E, 0x58, 0xB8), r * 0.08);
    // two white highlights
    cx.begin_path();
    cx.move_to(-0.05 * r, -0.85 * r);
    cx.line_to(-0.62 * r, -0.36 * r);
    cx.line_to(-0.12 * r, -0.3 * r);
    cx.close_path();
    cx.fill(Col::rgba(255, 255, 255, 190));
    cx.begin_path();
    cx.ellipse(0.42 * r, -0.2 * r, 0.09 * r, 0.16 * r, 0.3);
    cx.fill(Col::rgba(255, 255, 255, 150));
}

pub fn draw_pickup(cx: &mut Cx, p: &PickupView) {
    let alpha = p.alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 || p.r <= 0.0 {
        return;
    }
    cx.save();
    cx.alpha *= alpha;
    ground_shadow(cx, p);
    cx.translate(p.x, p.y);
    // the turn about the vertical axis: the face narrows to a sliver but never vanishes
    let squash = p.spin.cos().abs().max(0.14);
    match p.kind {
        PickupKind::Cash => draw_coin(cx, p.r, squash),
        PickupKind::Gem => draw_gem(cx, p.r, squash),
    }
    cx.restore();
}
