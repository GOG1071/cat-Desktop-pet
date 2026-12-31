//! SPIKE: `draw_item` into a vello `Scene`. Copy of cat-engine's render modules (toast left out); `canvas.rs` is the only
//! module that differs (vello instead of tiny-skia). Everything above the canvas (solve, build, the distance field, trace)
//! is the unchanged CPU code, so the CPU cost measured here is what a GPU raster still leaves on the CPU.

mod canvas;
mod cat;
mod coat;
mod designer;
mod face;
mod field;
mod fx;
mod math;
mod rims;
mod shadow;
mod skeleton;
mod stripes;
mod volumes;
mod yarn;

use crate::contract::Item;
use canvas::{Aff, Cx};
use std::cell::RefCell;

pub use coat::coat_names;

thread_local! {
    static RIG: RefCell<volumes::Rig> = RefCell::new(volumes::Rig::new());
}

/// `origin` is the scene's top-left in surface CSS px, `dpr` device px per CSS px (same meaning as cat-engine's).
fn base(origin: (f64, f64), dpr: f64) -> Aff {
    Aff { a: dpr, b: 0.0, c: 0.0, d: dpr, e: -origin.0 * dpr, f: -origin.1 * dpr }
}

pub fn draw_item(scene: &mut vello::Scene, item: &Item, origin: (f64, f64), dpr: f64) {
    let mut cx = Cx::new(scene, base(origin, dpr));
    match item {
        Item::Cat(pose, opts) => RIG.with(|r| cat::draw_cat(&mut r.borrow_mut(), &mut cx, pose, opts)),
        Item::Yarn(y, outline, shadow) => yarn::draw_yarn(&mut cx, y, *outline, *shadow),
        Item::Ripple(r) => yarn::draw_ripple(&mut cx, r),
    }
}
