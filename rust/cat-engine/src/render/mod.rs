//! 2D drawing with tiny-skia (render lane, phase 2). f32 lives here and nowhere else.

use crate::contract::{Item, ToastView};

/// Draws one item into `pm`. `origin` is the pixmap's top-left in surface CSS px, `dpr` the device pixels per CSS px.
pub fn draw_item(pm: &mut tiny_skia::PixmapMut, item: &Item, origin: (f64, f64), dpr: f64) {
    let _ = (pm, item, origin, dpr);
    unimplemented!("render lane, phase 2")
}

/// Draws the toast pill. `now_ms` drives the 0.22 s ease fade and slide; `surface_w`/`surface_h` place it.
pub fn draw_toast(pm: &mut tiny_skia::PixmapMut, t: &ToastView, now_ms: f64, surface_w: f64, surface_h: f64, origin: (f64, f64), dpr: f64) {
    let _ = (pm, t, now_ms, surface_w, surface_h, origin, dpr);
    unimplemented!("render lane, phase 2")
}
