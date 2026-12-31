//! Compose and damage (plan phase 4, B5/B6): format-converting blit from a scratch RGBA pixmap into shm bytes, merged
//! damage rects, and the per-buffer damage accumulation that makes a rotating pool equal a full redraw. No Wayland
//! connection is needed here, so `tests/compose_test.rs` runs without a compositor.
//!
//! tiny-skia pixmaps are premultiplied RGBA8 (bytes R,G,B,A). `Abgr8888` has that byte order in memory (little endian),
//! so it is a plain copy; `Argb8888` is B,G,R,A in memory and gets an R/B swap. Never draw tiny-skia into shm bytes
//! directly: that would show up as swapped red and blue.

use cat_engine::Rect;
use smithay_client_toolkit::reexports::client::protocol::wl_shm;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixFmt {
    Abgr8888,
    Argb8888,
}

impl PixFmt {
    pub fn wl(self) -> wl_shm::Format {
        match self {
            PixFmt::Abgr8888 => wl_shm::Format::Abgr8888,
            PixFmt::Argb8888 => wl_shm::Format::Argb8888,
        }
    }
}

/// B6: prefer `Abgr8888` when listed, else `Argb8888` (a compositor must list it); `None` = no usable format (exit 12).
pub fn pick_format(listed: &[wl_shm::Format]) -> Option<PixFmt> {
    [PixFmt::Abgr8888, PixFmt::Argb8888].into_iter().find(|f| listed.contains(&f.wl()))
}

/// Half-open pixel rectangle in buffer pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl IRect {
    pub fn full(w: i32, h: i32) -> IRect {
        IRect { x0: 0, y0: 0, x1: w, y1: h }
    }
    pub fn w(&self) -> i32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> i32 {
        self.y1 - self.y0
    }
    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
    fn overlaps(&self, o: &IRect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
    fn hull(&self, o: &IRect) -> IRect {
        IRect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
}

/// Surface CSS-px box to buffer pixels: rounded outward, clipped to the buffer; `None` when nothing is left.
pub fn to_pixels(r: &Rect, scale: f64, w: i32, h: i32) -> Option<IRect> {
    let c = |v: f64, hi: i32, up: bool| (if up { (v * scale).ceil() } else { (v * scale).floor() }).clamp(0.0, hi as f64) as i32;
    let out = IRect { x0: c(r.x0, w, false), y0: c(r.y0, h, false), x1: c(r.x1, w, true), y1: c(r.y1, h, true) };
    (!out.is_empty()).then_some(out)
}

/// Rects that overlap are replaced by their hull until none overlap; more than `MAX_RECTS` collapse into one hull so the
/// per-rect scratch work stays bounded.
pub fn merge(mut rects: Vec<IRect>) -> Vec<IRect> {
    const MAX_RECTS: usize = 12;
    rects.retain(|r| !r.is_empty());
    loop {
        let mut merged = false;
        'scan: for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                if rects[i].overlaps(&rects[j]) {
                    rects[i] = rects[i].hull(&rects[j]);
                    rects.swap_remove(j);
                    merged = true;
                    break 'scan;
                }
            }
        }
        if !merged {
            break;
        }
    }
    if rects.len() > MAX_RECTS {
        let hull = rects.iter().skip(1).fold(rects[0], |a, b| a.hull(b));
        return vec![hull];
    }
    rects
}

/// Copies `w*h` premultiplied RGBA pixels into `dst` at (`x`, `y`) with row stride `stride` bytes, converting to `fmt`.
pub fn blit(src: &[u8], w: usize, h: usize, dst: &mut [u8], stride: usize, x: usize, y: usize, fmt: PixFmt) {
    for row in 0..h {
        let s = &src[row * w * 4..(row + 1) * w * 4];
        let d = &mut dst[(y + row) * stride + x * 4..][..w * 4];
        match fmt {
            PixFmt::Abgr8888 => d.copy_from_slice(s),
            PixFmt::Argb8888 => {
                for (dp, sp) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
                    dp.copy_from_slice(&[sp[2], sp[1], sp[0], sp[3]]);
                }
            }
        }
    }
}

/// Draws every merged damage rect into `canvas`: per rect, clear the scratch RGBA buffer, let `draw` paint into a
/// `PixmapMut` whose top-left is `origin` (surface CSS px) at `scale` device px per CSS px, then blit with conversion.
pub fn render_rects(
    canvas: &mut [u8],
    stride: usize,
    fmt: PixFmt,
    rects: &[IRect],
    scale: f64,
    scratch: &mut Vec<u8>,
    draw: &mut dyn FnMut(&mut tiny_skia::PixmapMut, (f64, f64), f64),
) {
    for r in rects {
        let (w, h) = (r.w() as usize, r.h() as usize);
        let need = w * h * 4;
        if scratch.len() < need {
            scratch.resize(need, 0);
        }
        let buf = &mut scratch[..need];
        buf.fill(0);
        if let Some(mut pm) = tiny_skia::PixmapMut::from_bytes(buf, w as u32, h as u32) {
            draw(&mut pm, (r.x0 as f64 / scale, r.y0 as f64 / scale), scale);
        }
        blit(&scratch[..need], w, h, canvas, stride, r.x0 as usize, r.y0 as usize, fmt);
    }
}

/// Damage this frame leaves behind: its own boxes plus the previous frame's (where things used to be). `prev` is
/// replaced by this frame's boxes.
pub fn frame_damage(dirty: &[Rect], prev: &mut Vec<Rect>, scale: f64, w: i32, h: i32) -> Vec<IRect> {
    let all: Vec<IRect> = dirty.iter().chain(prev.iter()).filter_map(|r| to_pixels(r, scale, w, h)).collect();
    *prev = dirty.to_vec();
    merge(all)
}

/// Buffer age without the protocol: per buffer, the damage accumulated since that buffer was last drawn (B5).
#[derive(Debug, Default)]
pub struct DamageRing {
    pending: Vec<Vec<IRect>>,
    size: (i32, i32),
}

impl DamageRing {
    pub fn new(w: i32, h: i32) -> DamageRing {
        DamageRing { pending: Vec::new(), size: (w, h) }
    }
    pub fn len(&self) -> usize {
        self.pending.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
    /// A freshly allocated buffer is blank: all of it is damaged.
    pub fn add_buffer(&mut self) -> usize {
        self.pending.push(vec![IRect::full(self.size.0, self.size.1)]);
        self.pending.len() - 1
    }
    /// Surface size changed: every buffer is dropped by the caller; start over.
    pub fn reset(&mut self, w: i32, h: i32) {
        self.pending.clear();
        self.size = (w, h);
    }
    /// A frame's damage lands on every buffer: each shows an older frame.
    pub fn push(&mut self, damage: &[IRect]) {
        for p in &mut self.pending {
            p.extend_from_slice(damage);
            let merged = merge(std::mem::take(p));
            *p = merged;
        }
    }
    /// What buffer `i` must repaint now; it is current afterwards.
    pub fn take(&mut self, i: usize) -> Vec<IRect> {
        std::mem::take(&mut self.pending[i])
    }
}

/// What to do for the next frame given which buffers the compositor still holds (`true` = held).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Use(usize),
    Alloc,
    /// All `max` buffers are held: skip the frame; the damage stays where it is (nothing was stepped).
    Skip,
}

/// Pool of 2 in practice, 3 at most: a free existing buffer first, a new one only when all existing are held.
pub fn pick(held: &[bool], max: usize) -> Pick {
    match held.iter().position(|h| !h) {
        Some(i) => Pick::Use(i),
        None if held.len() < max => Pick::Alloc,
        None => Pick::Skip,
    }
}
