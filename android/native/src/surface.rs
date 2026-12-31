//! Surface drawing (contract A4): tiny-skia CPU into a scratch pixmap, then rows copied into the locked
//! `ANativeWindow` buffer (RGBA_8888, premultiplied, which is what tiny-skia produces). The buffer stride is
//! respected: tiny-skia needs a tightly packed pixmap, the window buffer is `stride` pixels per row.

use cat_engine::render::draw_item;
use cat_engine::Item;
use std::mem::MaybeUninit;
use tiny_skia::Pixmap;

/// One reusable pixmap (the window's buffer size changes rarely, so it is kept between frames).
#[derive(Default)]
pub struct Scratch {
    pm: Option<Pixmap>,
}

impl Scratch {
    /// Clears to transparent and draws `item` so that the pixmap's top-left is `origin` in engine CSS px and one CSS px
    /// is `dpr` buffer px.
    pub fn draw(&mut self, w: u32, h: u32, item: &Item, origin: (f64, f64), dpr: f64) -> Result<&Pixmap, String> {
        if self.pm.as_ref().map(|p| (p.width(), p.height())) != Some((w, h)) {
            self.pm = Some(Pixmap::new(w, h).ok_or_else(|| format!("cannot allocate a {w}x{h} pixmap"))?);
        }
        let pm = self.pm.as_mut().ok_or("no pixmap")?;
        pm.fill(tiny_skia::Color::TRANSPARENT);
        draw_item(&mut pm.as_mut(), item, origin, dpr);
        Ok(pm)
    }
}

/// Copies `src` (tightly packed RGBA) into a window buffer of `stride_px` pixels per row. Only the visible `src.width()`
/// pixels of each row are written; padding stays untouched.
pub fn blit(dst: &mut [MaybeUninit<u8>], stride_px: usize, src: &Pixmap) -> Result<(), String> {
    let (w, h) = (src.width() as usize, src.height() as usize);
    if stride_px < w || dst.len() < stride_px * 4 * (h.saturating_sub(1)) + w * 4 {
        return Err(format!("window buffer too small: {} bytes, stride {stride_px}, need {w}x{h}", dst.len()));
    }
    let row = w * 4;
    for y in 0..h {
        let s = &src.data()[y * row..(y + 1) * row];
        let d = &mut dst[y * stride_px * 4..y * stride_px * 4 + row];
        // SAFETY: both slices are `row` bytes long and cannot overlap (distinct allocations).
        unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), d.as_mut_ptr().cast::<u8>(), row) };
    }
    Ok(())
}

/// Locks the window, draws the item at screen px `(left, top)` and posts. `k` is the buffer scale (`min(density,
/// renderScaleCap)`), so buffer px = (screen px - window origin) * k.
#[cfg(target_os = "android")]
pub fn present(
    win: &ndk::native_window::NativeWindow,
    scratch: &mut Scratch,
    item: &Item,
    left_px: i32,
    top_px: i32,
    density: f64,
    k: f64,
) -> Result<(), String> {
    use ndk::hardware_buffer_format::HardwareBufferFormat;
    if win.format() != HardwareBufferFormat::R8G8B8A8_UNORM {
        // 0, 0 keeps the size Kotlin fixed on the SurfaceView; the format is what a default holder gets wrong.
        win.set_buffers_geometry(0, 0, Some(HardwareBufferFormat::R8G8B8A8_UNORM)).map_err(|e| format!("setBuffersGeometry: {e}"))?;
    }
    let mut guard = win.lock(None).map_err(|e| format!("ANativeWindow_lock: {e}"))?;
    if guard.format() != HardwareBufferFormat::R8G8B8A8_UNORM {
        return Err(format!("window buffer format is {:?}, not RGBA_8888", guard.format()));
    }
    let (w, h, stride) = (guard.width(), guard.height(), guard.stride());
    let origin = (left_px as f64 / density, top_px as f64 / density);
    // Buffer px per CSS px is k = min(density, renderScaleCap): Kotlin sizes the buffer window x min(1, cap / density).
    let pm = scratch.draw(w as u32, h as u32, item, origin, k)?;
    let bytes = guard.bytes().ok_or("window buffer has no known pixel size")?;
    blit(bytes, stride, pm)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cat_engine::{HostCmd, World};
    use serde_json::json;

    #[test]
    fn blit_writes_visible_pixels_only_and_respects_stride() {
        let mut w = World::new(1);
        w.apply(&HostCmd::Resize { w: 400.0, h: 800.0, scale: 2.0 }, 0.0);
        w.apply(&HostCmd::Config { silent: true, config: json!({"scale": 1.0, "mode": "roam"}) }, 0.0);
        let out = w.step(0.033, 0.0);
        let probe = w.probe();
        let item = out.frame.items.iter().find(|i| matches!(i, Item::Cat(..))).expect("a cat").clone();
        let (cw, ch, stride) = (200usize, 200usize, 256usize);
        let mut buf = vec![MaybeUninit::new(0xEEu8); stride * ch * 4];
        let mut s = Scratch::default();
        // Place the cat's ground point at the middle of the buffer: origin = ground - (100, 100) / dpr.
        let dpr = 1.0;
        let origin = (probe[0].x - 100.0 / dpr, probe[0].y - 100.0 / dpr);
        let pm = s.draw(cw as u32, ch as u32, &item, origin, dpr).expect("draw");
        assert!(pm.pixels().iter().any(|p| p.alpha() > 0), "the cat drew something");
        blit(&mut buf, stride, pm).expect("blit");
        let b: Vec<u8> = buf.iter().map(|m| unsafe { m.assume_init() }).collect();
        assert!(b[..cw * 4].iter().zip(pm.data()).all(|(a, e)| a == e), "row 0 equals the pixmap");
        assert!(b[cw * 4..stride * 4].iter().all(|&v| v == 0xEE), "row padding untouched");
        let r = 150;
        assert_eq!(&b[r * stride * 4..r * stride * 4 + cw * 4], &pm.data()[r * cw * 4..(r + 1) * cw * 4], "row {r} lands at its stride");
    }
}
