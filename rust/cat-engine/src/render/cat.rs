//! `CatRig.draw` (`rig.js:1701-1727`): solve, build, shadow, back effects, skin, outline, fur, coat details, face, rims,
//! collar, front effects, bones.

use super::canvas::Cx;
use super::coat::{coat, Col};
use super::field::{curves, Which};
use super::fx::{draw_bones, draw_fx, Layer};
use super::skeleton::solve;
use super::volumes::Rig;
use crate::contract::{DrawOpts, Pose};

const STICKER: Col = Col::rgb(0xF6, 0xF6, 0xF3);
/// `DIM.outline`: how far the sticker outline stands off the fur.
const OUTLINE: f64 = 3.1;

pub fn draw_cat(rig: &mut Rig, cx: &mut Cx, pose: &Pose, o: &DrawOpts) {
    let coat = coat(&o.coat);
    let px = o.px;
    let hi = px > 3.0;
    let step = if hi { 1 } else { 2 };
    let mut sk = solve(pose, coat);
    rig.build(&mut sk, pose, false, coat);
    cx.save();
    cx.translate(o.x, o.y);
    cx.scale(o.scale, o.scale);
    if o.shadow {
        rig.draw_shadow(cx, pose, hi);
    }
    if o.fx {
        draw_fx(cx, pose, Layer::Back, &sk, None);
    }
    if hi {
        rig.build(&mut sk, pose, true, coat);
    }
    rig.supports(step);
    rig.skin(px, step, &sk, pose);
    if o.outline {
        let loops = rig.trace(Which::Sum, OUTLINE, 6, None);
        curves(cx, &loops);
        cx.fill(STICKER);
    }
    let loops = rig.trace(Which::Sum, 0.0, 1, None);
    curves(cx, &loops);
    cx.fill(coat.fur);
    if coat.styled {
        cx.save();
        cx.clip();
        rig.draw_designer(cx, &sk, pose, hi, coat);
        cx.restore();
    }
    if coat.stripe.is_some() {
        cx.save();
        cx.clip();
        rig.draw_stripes(cx, &sk, pose, hi, coat);
        cx.restore();
    }
    rig.draw_face(cx, &sk, pose, px, hi, coat);
    rig.draw_rims(cx, px, &sk, coat);
    if coat.collar.is_some() {
        rig.draw_collar(cx, &sk, coat);
    }
    if o.fx {
        let v = &o.view;
        let local = [(v.x0 - o.x) / o.scale, (v.y0 - o.y) / o.scale, (v.x1 - o.x) / o.scale, (v.y1 - o.y) / o.scale];
        draw_fx(cx, pose, Layer::Front, &sk, Some(local));
    }
    if o.bones {
        draw_bones(cx, &sk, o.scale);
    }
    cx.restore();
}
