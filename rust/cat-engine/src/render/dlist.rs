//! Display-list drawing: the same cat, yarn and ripple drawing as the CPU and GPU paths, recorded into a flat `f32` list
//! (`canvas_dl.rs` documents the format) that a host replays with its own canvas API (Android: `lockHardwareCanvas`).
//! Only `canvas` differs: every other module of `render/` is compiled a third time over `canvas_dl.rs` by the `#[path]`
//! lines below, so the three backends cannot drift apart (one drawing source). There is no toast: the host draws none.
#![allow(dead_code)]

#[path = "canvas_dl.rs"]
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

use crate::contract::Item;
use canvas::{Aff, Cx};
use std::cell::RefCell;

pub use field::force_scalar;
pub use canvas::{
    DisplayList, OP_CLIP, OP_CLIP_NONE, OP_FILL, OP_FILL_GRAD, OP_PATH, OP_RESTORE, OP_SAVE, OP_STROKE, VERSION, V_CLOSE, V_CUBIC, V_LINE, V_MOVE, V_QUAD,
};

thread_local! {
    static RIG: RefCell<volumes::Rig> = RefCell::new(volumes::Rig::new());
}

/// Same matrix as the other paths: the list's top-left sits at `origin` (surface CSS px), `dpr` device px per CSS px.
fn base(origin: (f64, f64), dpr: f64) -> Aff {
    Aff { a: dpr, b: 0.0, c: 0.0, d: dpr, e: -origin.0 * dpr, f: -origin.1 * dpr }
}

/// Records one item into `dl` (replacing what it held), device px, y down. Same arguments and meaning as `render::draw_item`.
pub fn record_item(dl: &mut DisplayList, item: &Item, origin: (f64, f64), dpr: f64) {
    let mut cx = Cx::new(dl, base(origin, dpr));
    match item {
        Item::Cat(pose, opts) => RIG.with(|r| cat::draw_cat(&mut r.borrow_mut(), &mut cx, pose, opts)),
        Item::Yarn(y, outline, shadow) => yarn::draw_yarn(&mut cx, y, *outline, *shadow),
        Item::Ripple(r) => yarn::draw_ripple(&mut cx, r),
        Item::Pickup(p) => pickup::draw_pickup(&mut cx, p),
    }
}
