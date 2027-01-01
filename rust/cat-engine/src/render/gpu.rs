//! GPU drawing (cargo feature `gpu`): the same cat, yarn, ripple and toast drawing as the CPU path, recorded into a vello
//! `Scene` instead of rasterised by tiny-skia. Only `canvas` differs: every other module of `render/` is compiled a second
//! time over `canvas_gpu.rs` by the `#[path]` lines below, so the two backends cannot drift apart (one drawing source).
//!
//! The scene is encoded here and drawn by `vello::Renderer` (the host owns the device; `GpuTarget` in this module is the
//! headless one the goldens and the bench use). The distance-field skin is still CPU geometry: only rasterisation moves.
#![allow(dead_code)]

#[path = "canvas_gpu.rs"]
mod canvas;
#[path = "cat.rs"]
mod cat;
#[path = "coat.rs"]
mod coat;
#[path = "designer.rs"]
mod designer;
#[path = "face.rs"]
mod face;
#[path = "field.rs"]
mod field;
#[path = "fx.rs"]
mod fx;
#[path = "math.rs"]
mod math;
#[path = "pickup.rs"]
mod pickup;
#[path = "rims.rs"]
mod rims;
#[path = "shadow.rs"]
mod shadow;
#[path = "skeleton.rs"]
mod skeleton;
#[path = "stripes.rs"]
mod stripes;
#[path = "toast.rs"]
mod toast;
#[path = "volumes.rs"]
mod volumes;
#[path = "yarn.rs"]
mod yarn;

use crate::contract::{Item, ToastView};
use canvas::{Aff, Cx};
use std::cell::RefCell;
use vello::Scene;

thread_local! {
    static RIG: RefCell<volumes::Rig> = RefCell::new(volumes::Rig::new());
}

/// Same matrix as the CPU path: the scene's top-left sits at `origin` (surface CSS px), `dpr` device px per CSS px.
fn base(origin: (f64, f64), dpr: f64) -> Aff {
    Aff { a: dpr, b: 0.0, c: 0.0, d: dpr, e: -origin.0 * dpr, f: -origin.1 * dpr }
}

/// Records one item into `scene` (device px, y down). Same arguments and meaning as `render::draw_item`.
pub fn draw_item(scene: &mut Scene, item: &Item, origin: (f64, f64), dpr: f64) {
    let mut cx = Cx::new(scene, base(origin, dpr));
    match item {
        Item::Cat(pose, opts) => RIG.with(|r| cat::draw_cat(&mut r.borrow_mut(), &mut cx, pose, opts)),
        Item::Yarn(y, outline, shadow) => yarn::draw_yarn(&mut cx, y, *outline, *shadow),
        Item::Ripple(r) => yarn::draw_ripple(&mut cx, r),
        Item::Pickup(p) => pickup::draw_pickup(&mut cx, p),
    }
}

/// Records the toast pill. The pill, ring, blurred shadow and glyphs are rasterised into a small bitmap by the same code as
/// the CPU path and composited by vello as one image (the text raster is CPU work, but only while a toast is on screen).
pub fn draw_toast(scene: &mut Scene, t: &ToastView, now_ms: f64, surface_w: f64, surface_h: f64, origin: (f64, f64), dpr: f64) {
    let mut cx = Cx::new(scene, base(origin, dpr));
    toast::draw_toast(&mut cx, t, now_ms, surface_w, surface_h);
}
