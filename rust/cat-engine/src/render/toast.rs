//! The toast pill (`www/index.html:28-53`, `pet-app.js:99-105`): a dark pill with a ring and a blurred drop shadow, the text
//! in `600 13px/1.3 "Segoe UI", system-ui, sans-serif` via cosmic-text, centred, 36 px from the bottom. It fades in and out
//! over 0.22 s with CSS `ease` and slides 12 px while it does. A missing font logs once and draws the pill without text.

use super::canvas::Cx;
use crate::contract::ToastView;
use cosmic_text::{fontdb, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache};
use std::cell::RefCell;
use tiny_skia::{BlendMode, FillRule, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Transform};

/// `transition: opacity 0.22s ease, transform 0.22s ease`.
const FADE_MS: f64 = 220.0;
const SLIDE_PX: f64 = 12.0;
const BOTTOM: f64 = 36.0;
const PAD_X: f64 = 16.0;
const PAD_Y: f64 = 8.0;
const FONT_PX: f64 = 13.0;
const LINE_H: f64 = FONT_PX * 1.3;
const SHADOW_DY: f64 = 8.0;
const SHADOW_BLUR: f64 = 24.0;
/// Room round the pill for the shadow (CSS px): the blur reaches `SHADOW_BLUR` and the shadow sits `SHADOW_DY` lower.
const MARGIN: f64 = SHADOW_BLUR + SHADOW_DY + 4.0;

/// `cubic-bezier(0.25, 0.1, 0.25, 1)`: the CSS `ease` curve, progress `x` in 0..=1 to the eased value.
fn ease(x: f64) -> f64 {
    let (x1, y1, x2, y2) = (0.25, 0.1, 0.25, 1.0);
    let bez = |a: f64, b: f64, t: f64| 3.0 * a * (1.0 - t).powi(2) * t + 3.0 * b * (1.0 - t) * t * t + t.powi(3);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if bez(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez(y1, y2, (lo + hi) / 2.0)
}

/// The toast's opacity (0..=1) and downward offset in CSS px at `now_ms`: the state of the CSS transition started when the
/// `show` class went on (`shown_ms`) and, if set, reversed when it came off (`hide_ms`, from the level reached by then).
pub fn toast_state(t: &ToastView, now_ms: f64) -> (f64, f64) {
    let up = |at: f64| ease((now_ms - at) / FADE_MS);
    let v = match t.hide_ms {
        None => up(t.shown_ms),
        Some(h) => {
            let reached = ease((h - t.shown_ms) / FADE_MS);
            reached * (1.0 - ease((now_ms - h) / FADE_MS))
        }
    };
    (v, SLIDE_PX * (1.0 - v))
}

struct Text {
    fs: FontSystem,
    swash: SwashCache,
    /// The family of the face the font query found; `None` = no font at all (logged once).
    family: Option<String>,
}

impl Text {
    fn new() -> Self {
        Self::with(FontSystem::new())
    }

    fn with(fs: FontSystem) -> Self {
        let family = resolve_family(&fs);
        if family.is_none() {
            eprintln!("cat-engine: toast: no font matches \"Segoe UI\", system-ui, sans-serif; drawing the toast without text");
        }
        Text { fs, swash: SwashCache::new(), family }
    }
}

/// The CSS stack `"Segoe UI", system-ui, sans-serif` as fontconfig would resolve it: "Segoe UI" if installed, else the
/// family fontconfig names for `system-ui` (cosmic-text has no fontconfig of its own: its generic sans-serif is the fixed
/// name "Open Sans"). `None` = no usable face.
fn resolve_family(fs: &FontSystem) -> Option<String> {
    let db = fs.db();
    let has = |name: &str| db.query(&fontdb::Query { families: &[Family::Name(name)], weight: fontdb::Weight(600), ..fontdb::Query::default() }).is_some();
    if has("Segoe UI") {
        return Some("Segoe UI".into());
    }
    let fc = std::process::Command::new("fc-match").args(["-f", "%{family}", "system-ui"]).output().ok();
    let named = fc.and_then(|o| String::from_utf8(o.stdout).ok()).and_then(|s| s.split(',').next().map(|n| n.trim().to_string()));
    if let Some(n) = named.filter(|n| !n.is_empty() && has(n)) {
        return Some(n);
    }
    // fontconfig absent or its answer not loadable: the generic sans-serif of the database, if there is one
    let q = fontdb::Query { families: &[Family::SansSerif], weight: fontdb::Weight(600), ..fontdb::Query::default() };
    db.query(&q).and_then(|id| db.face(id)).and_then(|f| f.families.first().map(|n| n.0.clone()))
}

thread_local! {
    static TEXT: RefCell<Option<Text>> = const { RefCell::new(None) };
}

/// Replaces this thread's font system with one that holds no font, to exercise the missing-font path (the test of C4.2).
pub fn use_empty_font_db() {
    let fs = FontSystem::new_with_locale_and_db("en-US".into(), fontdb::Database::new());
    TEXT.with(|c| *c.borrow_mut() = Some(Text::with(fs)));
}

/// A stadium (pill) path of the rect `x, y, w, h` with the radius `h / 2`, grown by `grow` on every side.
fn pill(x: f64, y: f64, w: f64, h: f64, grow: f64) -> Option<Path> {
    const K: f64 = 0.552_284_75;
    let (x, y, w, h) = ((x - grow) as f32, (y - grow) as f32, (w + 2.0 * grow) as f32, (h + 2.0 * grow) as f32);
    let r = (h / 2.0).min(w / 2.0);
    let k = r * K as f32;
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    b.close();
    b.finish()
}

fn paint(r: u8, g: u8, b: u8, a: f32, mode: BlendMode) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(r, g, b, (a * 255.0).round() as u8);
    p.anti_alias = true;
    p.blend_mode = mode;
    p
}

/// Gaussian blur of the alpha plane `a` (w x h), `sigma` in pixels.
fn blur(a: &mut [f32], w: usize, h: usize, sigma: f32) {
    let rad = (sigma * 3.0).ceil() as i32;
    let mut k: Vec<f32> = (-rad..=rad).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let s: f32 = k.iter().sum();
    k.iter_mut().for_each(|v| *v /= s);
    let mut tmp = vec![0.0f32; a.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (i, kv) in k.iter().enumerate() {
                let xx = x as i32 + i as i32 - rad;
                if xx >= 0 && (xx as usize) < w {
                    acc += a[y * w + xx as usize] * kv;
                }
            }
            tmp[y * w + x] = acc;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (i, kv) in k.iter().enumerate() {
                let yy = y as i32 + i as i32 - rad;
                if yy >= 0 && (yy as usize) < h {
                    acc += tmp[yy as usize * w + x] * kv;
                }
            }
            a[y * w + x] = acc;
        }
    }
}

/// Source-over of one straight-alpha colour onto a premultiplied pixel.
fn over(dst: &mut tiny_skia::PremultipliedColorU8, c: Color) {
    let a = c.a() as f32 / 255.0;
    let mix = |s: u8, d: u8| (s as f32 * a + d as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
    let na = (255.0 * a + dst.alpha() as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
    let (r, g, b) = (mix(c.r(), dst.red()).min(na), mix(c.g(), dst.green()).min(na), mix(c.b(), dst.blue()).min(na));
    *dst = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, na).unwrap_or(*dst);
}

pub fn draw_toast(cx: &mut Cx, t: &ToastView, now_ms: f64, w: f64, h: f64) {
    let (opacity, slide) = toast_state(t, now_ms);
    if opacity <= 0.0 {
        return;
    }
    let dpr = cx.m.factor();
    TEXT.with(|cell| {
        let mut slot = cell.borrow_mut();
        let text = slot.get_or_insert_with(Text::new);
        // measure at device size so the glyph advances match what is drawn
        let metrics = Metrics::new((FONT_PX * dpr) as f32, (LINE_H * dpr) as f32);
        let mut text_w = 0.0;
        let mut buf = None;
        if let Some(fam) = text.family.clone() {
            let mut b = Buffer::new(&mut text.fs, metrics);
            let attrs = Attrs::new().family(Family::Name(&fam)).weight(fontdb::Weight(600));
            b.set_size(None, None);
            b.set_text(&t.text, &attrs, Shaping::Advanced, None);
            b.shape_until_scroll(&mut text.fs, false);
            text_w = b.layout_runs().map(|r| r.line_w as f64).fold(0.0, f64::max) / dpr;
            buf = Some(b);
        }
        let (pw, ph) = (text_w + 2.0 * PAD_X, LINE_H + 2.0 * PAD_Y);
        // the pill in surface CSS px, centred, `BOTTOM` above the bottom edge, shifted by the slide
        let (px, py) = ((w - pw) / 2.0, h - BOTTOM - ph + slide);
        // scratch pixmap covering the pill plus its shadow, on whole device pixels
        let (ox, oy) = cx.m.apply(px - MARGIN, py - MARGIN);
        let (ix, iy) = (ox.floor() as i64, oy.floor() as i64);
        let (sw, sh) = (((pw + 2.0 * MARGIN) * dpr).ceil() as u32 + 2, ((ph + 2.0 * MARGIN) * dpr).ceil() as u32 + 2);
        let Some(mut scratch) = Pixmap::new(sw, sh) else { return };
        // surface CSS px -> scratch device px
        let tf = Transform::from_row(cx.m.a as f32, cx.m.b as f32, cx.m.c as f32, cx.m.d as f32, (cx.m.e - ix as f64) as f32, (cx.m.f - iy as f64) as f32);
        // 1) the drop shadow: 0 8px 24px rgba(0,0,0,.28), blur sigma = 12 px
        let mut shadow = Pixmap::new(sw, sh).expect("shadow pixmap");
        if let Some(p) = pill(px, py + SHADOW_DY, pw, ph, 0.0) {
            shadow.fill_path(&p, &paint(0, 0, 0, 1.0, BlendMode::SourceOver), FillRule::Winding, tf, None);
        }
        let mut a: Vec<f32> = shadow.pixels().iter().map(|p| p.alpha() as f32 / 255.0).collect();
        blur(&mut a, sw as usize, sh as usize, (SHADOW_BLUR / 2.0 * dpr) as f32);
        for (d, v) in scratch.pixels_mut().iter_mut().zip(&a) {
            let al = (v * 0.28 * 255.0).round() as u8;
            *d = tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, al).unwrap();
        }
        // 2) the 1 px ring `0 0 0 1px rgba(255,255,255,.14)`, then clear the border box: box shadows show outside it only
        if let Some(p) = pill(px, py, pw, ph, 1.0) {
            scratch.fill_path(&p, &paint(255, 255, 255, 0.14, BlendMode::SourceOver), FillRule::Winding, tf, None);
        }
        let Some(body) = pill(px, py, pw, ph, 0.0) else { return };
        scratch.fill_path(&body, &paint(0, 0, 0, 1.0, BlendMode::DestinationOut), FillRule::Winding, tf, None);
        // 3) the pill: rgba(15,15,18,.84)
        scratch.fill_path(&body, &paint(15, 15, 18, 0.84, BlendMode::SourceOver), FillRule::Winding, tf, None);
        // 4) the text, #f6f6f3, its line box starting at the pill's padding
        if let Some(mut buf) = buf {
            let tp = cx.m.apply(px + PAD_X, py + PAD_Y);
            let (bx, by) = ((tp.0 as f64 - ix as f64).round() as i32, (tp.1 as f64 - iy as f64).round() as i32);
            let (w_i, h_i) = (sw as i32, sh as i32);
            let px_data = scratch.pixels_mut();
            buf.draw(&mut text.fs, &mut text.swash, Color::rgb(0xF6, 0xF6, 0xF3), |x, y, rw, rh, c| {
                for yy in y..y + rh as i32 {
                    for xx in x..x + rw as i32 {
                        let (sx, sy) = (bx + xx, by + yy);
                        if sx >= 0 && sy >= 0 && sx < w_i && sy < h_i && c.a() > 0 {
                            over(&mut px_data[(sy * w_i + sx) as usize], c);
                        }
                    }
                }
            });
        }
        // the whole element fades as one
        let pp = PixmapPaint { opacity: (opacity * cx.alpha) as f32, ..PixmapPaint::default() };
        cx.draw_pixmap(ix as i32, iy as i32, scratch.as_ref(), &pp);
    });
}
