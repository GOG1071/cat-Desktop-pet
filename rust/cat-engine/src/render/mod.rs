//! 2D drawing with tiny-skia (render lane, phase 2). f32 lives here and nowhere else. With the `gpu` feature `gpu` records
//! the same drawing into a vello scene (plans/native-linux-renderer/phase-2b-gpu-port.md).
//!
//! A port of the drawing of `www/engine/rig.js` (cat), `www/pet-app.js` (yarn ball, ripple) and the toast of
//! `www/index.html`. `draw_item` and `draw_toast` are the only entry points (contract C2).

mod canvas;
mod cat;
pub(crate) mod coat;
mod designer;
mod face;
mod field;
mod fx;
mod math;
mod pickup;
mod rims;
mod shadow;
mod skeleton;
mod stripes;
mod toast;
mod volumes;
mod yarn;

pub mod dlist;
#[cfg(feature = "gpu")]
pub mod gpu;
#[cfg(feature = "gpu")]
pub mod gpu_target;

use crate::contract::{Item, ToastView};
use canvas::{Aff, Cx};
use std::cell::RefCell;

pub use coat::{coat, coat_names, Coat};
pub use pickup::pickup_box;
pub use toast::{toast_state, use_empty_font_db};

thread_local! {
    /// The scratch buffers of the cat drawing (the JS keeps them at module level).
    static RIG: RefCell<volumes::Rig> = RefCell::new(volumes::Rig::new());
}

/// The matrix from surface CSS px to the pixmap: the pixmap's top-left sits at `origin`, `dpr` device px per CSS px.
fn base(origin: (f64, f64), dpr: f64) -> Aff {
    Aff { a: dpr, b: 0.0, c: 0.0, d: dpr, e: -origin.0 * dpr, f: -origin.1 * dpr }
}

/// Draws one item into `pm`. `origin` is the pixmap's top-left in surface CSS px, `dpr` the device pixels per CSS px.
/// A cat is translated to `DrawOpts.x/y`, its ground point; yarn and ripples carry their own position.
pub fn draw_item(pm: &mut tiny_skia::PixmapMut, item: &Item, origin: (f64, f64), dpr: f64) {
    let mut cx = Cx::new(pm, base(origin, dpr));
    match item {
        Item::Cat(pose, opts) => RIG.with(|r| cat::draw_cat(&mut r.borrow_mut(), &mut cx, pose, opts)),
        Item::Yarn(y, outline, shadow) => yarn::draw_yarn(&mut cx, y, *outline, *shadow),
        Item::Ripple(r) => yarn::draw_ripple(&mut cx, r),
        Item::Pickup(p) => pickup::draw_pickup(&mut cx, p),
    }
}

/// Draws the toast pill. `now_ms` drives the 0.22 s ease fade and slide; `surface_w`/`surface_h` place it.
pub fn draw_toast(pm: &mut tiny_skia::PixmapMut, t: &ToastView, now_ms: f64, surface_w: f64, surface_h: f64, origin: (f64, f64), dpr: f64) {
    let mut cx = Cx::new(pm, base(origin, dpr));
    toast::draw_toast(&mut cx, t, now_ms, surface_w, surface_h);
}
