//! The same Canvas2D-shaped layer as `canvas.rs` / `canvas_gpu.rs`, but recording into a flat `f32` display list that a host
//! replays with its own 2D API (Android: `Surface.lockHardwareCanvas()` + `android.graphics.Canvas`). The API is identical
//! (the other render modules are compiled a third time over this file, see `dlist.rs`), so the whole drawing runs unchanged.
//!
//! Paths are transformed by the current matrix when a point is added (as in the other two canvases), so every coordinate in
//! the list is in device px and the replaying canvas keeps its identity matrix. Alpha (`cx.alpha`) is folded into the colours.
//!
//! Format (version [`VERSION`]): `data[0]` is the version, then ops until the end. Integers are exact small floats.
//!
//! | op | floats after it |
//! |----|-----------------|
//! | `OP_SAVE` 1 / `OP_RESTORE` 2 | none (emitted only around a clip, see `Cx::clip`) |
//! | `OP_PATH` 3 | `n`, then `n` floats of verbs: `V_MOVE x y`, `V_LINE x y`, `V_QUAD x1 y1 x y`, `V_CUBIC x1 y1 x2 y2 x y`, `V_CLOSE`. Replaces the current path; later ops use it. |
//! | `OP_FILL` 4 | `r g b a` (0..255, straight alpha, `a` fractional), non-zero fill of the current path |
//! | `OP_STROKE` 5 | `r g b a width`, round caps and joins |
//! | `OP_FILL_GRAD` 6 | `x0 y0 r0 x1 y1 r1`, matrix `a b c d e f`, `n`, `n` x `t r g b a`: two-point radial gradient (clamped), in the matrix, non-zero fill |
//! | `OP_CLIP` 7 | intersect the clip with the current path (anti-aliased, non-zero) |
//! | `OP_CLIP_NONE` 8 | the clip path was empty: everything is clipped away |
//!
//! A clip lasts to the `OP_RESTORE` of its enclosing `save`; the list can end with unbalanced `OP_SAVE`s (a clip at top level).

use super::coat::Col;

pub const VERSION: f32 = 1.0;
pub const OP_SAVE: f32 = 1.0;
pub const OP_RESTORE: f32 = 2.0;
pub const OP_PATH: f32 = 3.0;
pub const OP_FILL: f32 = 4.0;
pub const OP_STROKE: f32 = 5.0;
pub const OP_FILL_GRAD: f32 = 6.0;
pub const OP_CLIP: f32 = 7.0;
pub const OP_CLIP_NONE: f32 = 8.0;
pub const V_MOVE: f32 = 0.0;
pub const V_LINE: f32 = 1.0;
pub const V_QUAD: f32 = 2.0;
pub const V_CUBIC: f32 = 3.0;
pub const V_CLOSE: f32 = 4.0;

/// 2D affine: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy, Debug)]
pub struct Aff {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Aff {
    pub const fn identity() -> Aff {
        Aff { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 }
    }
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
    pub fn factor(&self) -> f64 {
        self.a.hypot(self.b)
    }
}

pub struct Grad {
    pub p0: (f64, f64, f64),
    pub p1: (f64, f64, f64),
    pub stops: Vec<(f32, Col)>,
}

struct Saved {
    m: Aff,
    alpha: f64,
    /// Whether the enclosing level had already emitted an `OP_SAVE`.
    saved: bool,
}

/// A recorded frame and the scratch the recorder reuses, so a steady state allocates nothing.
#[derive(Default)]
pub struct DisplayList {
    data: Vec<f32>,
    body: Vec<f32>,
    stack: Vec<Saved>,
}

impl DisplayList {
    pub fn new() -> DisplayList {
        DisplayList::default()
    }
    /// Empties the list (keeps the capacity) and writes the version.
    pub fn clear(&mut self) {
        self.data.clear();
        self.data.push(VERSION);
        self.body.clear();
        self.stack.clear();
    }
    pub fn data(&self) -> &[f32] {
        &self.data
    }
}

pub struct Cx<'a> {
    dl: &'a mut DisplayList,
    pub m: Aff,
    pub alpha: f64,
    /// Whether the current save level already emitted its `OP_SAVE` (a clip needs one to be undone by the restore).
    saved: bool,
    /// Points added to the current path (a path of fewer than two draws nothing, like tiny-skia's `finish`).
    pts: usize,
    has_pt: bool,
    /// The replayer's current path is this one (no segment since it was sent).
    emitted: bool,
}

impl<'a> Cx<'a> {
    /// Starts a frame: clears `dl` and records into it.
    pub fn new(dl: &'a mut DisplayList, m: Aff) -> Self {
        dl.clear();
        Cx { dl, m, alpha: 1.0, saved: false, pts: 0, has_pt: false, emitted: false }
    }
    pub fn save(&mut self) {
        self.dl.stack.push(Saved { m: self.m, alpha: self.alpha, saved: self.saved });
        self.saved = false;
    }
    pub fn restore(&mut self) {
        let s = self.dl.stack.pop().expect("restore without save");
        if self.saved {
            self.dl.data.push(OP_RESTORE);
        }
        self.saved = s.saved;
        self.m = s.m;
        self.alpha = s.alpha;
    }
    /// The display list has no bitmap op: only the toast draws bitmaps and the Android overlay shows none.
    pub fn draw_pixmap(&mut self, _x: i32, _y: i32, _src: tiny_skia::PixmapRef, _paint: &tiny_skia::PixmapPaint) {
        panic!("the display list backend cannot draw a bitmap (the toast is not drawn on Android)");
    }
    pub fn translate(&mut self, x: f64, y: f64) {
        self.m.e += self.m.a * x + self.m.c * y;
        self.m.f += self.m.b * x + self.m.d * y;
    }
    pub fn scale(&mut self, x: f64, y: f64) {
        self.m.a *= x;
        self.m.b *= x;
        self.m.c *= y;
        self.m.d *= y;
    }
    pub fn rotate(&mut self, r: f64) {
        let (c, s) = (r.cos(), r.sin());
        let m = self.m;
        self.m.a = m.a * c + m.c * s;
        self.m.b = m.b * c + m.d * s;
        self.m.c = -m.a * s + m.c * c;
        self.m.d = -m.b * s + m.d * c;
    }

    pub fn begin_path(&mut self) {
        self.dl.body.clear();
        self.pts = 0;
        self.has_pt = false;
        self.emitted = false;
    }
    fn seg(&mut self, verb: f32, pts: &[(f64, f64)]) {
        self.dl.body.push(verb);
        for p in pts {
            self.dl.body.extend_from_slice(&[p.0 as f32, p.1 as f32]);
        }
        self.pts += pts.len();
        self.emitted = false;
    }
    pub fn move_to(&mut self, x: f64, y: f64) {
        let p = self.m.apply(x, y);
        self.seg(V_MOVE, &[p]);
        self.has_pt = true;
    }
    pub fn line_to(&mut self, x: f64, y: f64) {
        if !self.has_pt {
            return self.move_to(x, y);
        }
        let p = self.m.apply(x, y);
        self.seg(V_LINE, &[p]);
    }
    pub fn quad_to(&mut self, cx: f64, cy: f64, x: f64, y: f64) {
        if !self.has_pt {
            self.move_to(cx, cy);
        }
        let (c, p) = (self.m.apply(cx, cy), self.m.apply(x, y));
        self.seg(V_QUAD, &[c, p]);
    }
    pub fn cubic_to(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64) {
        if !self.has_pt {
            self.move_to(x1, y1);
        }
        let (a, b, c) = (self.m.apply(x1, y1), self.m.apply(x2, y2), self.m.apply(x, y));
        self.seg(V_CUBIC, &[a, b, c]);
    }
    pub fn close_path(&mut self) {
        if self.has_pt {
            self.seg(V_CLOSE, &[]);
        }
    }
    pub fn arc(&mut self, cx: f64, cy: f64, r: f64, a0: f64, a1: f64) {
        self.ellipse_arc(cx, cy, r, r, 0.0, a0, a1);
    }
    pub fn ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, rot: f64) {
        self.ellipse_arc(cx, cy, rx, ry, rot, 0.0, std::f64::consts::TAU);
    }
    fn ellipse_arc(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, rot: f64, a0: f64, a1: f64) {
        let tau = std::f64::consts::TAU;
        let sweep = (a1 - a0).clamp(-tau, tau);
        let (cr, sr) = (rot.cos(), rot.sin());
        let at = |t: f64| (cx + rx * t.cos() * cr - ry * t.sin() * sr, cy + rx * t.cos() * sr + ry * t.sin() * cr);
        let dt = |t: f64| (-rx * t.sin() * cr - ry * t.cos() * sr, -rx * t.sin() * sr + ry * t.cos() * cr);
        let p = at(a0);
        self.line_to(p.0, p.1);
        let n = ((sweep.abs() / (std::f64::consts::PI / 2.0)).ceil() as usize).max(1);
        let step = sweep / n as f64;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        for i in 0..n {
            let (t0, t1) = (a0 + step * i as f64, a0 + step * (i + 1) as f64);
            let (p0, p1, d0, d1) = (at(t0), at(t1), dt(t0), dt(t1));
            self.cubic_to(p0.0 + d0.0 * k, p0.1 + d0.1 * k, p1.0 - d1.0 * k, p1.1 - d1.1 * k, p1.0, p1.1);
        }
        if sweep.abs() >= tau - 1e-12 {
            self.close_path();
        }
    }
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.move_to(x, y);
        self.line_to(x + w, y);
        self.line_to(x + w, y + h);
        self.line_to(x, y + h);
        self.close_path();
    }

    /// Sends the current path unless the replayer already has it; `false` = nothing to draw (fewer than two points).
    fn send_path(&mut self) -> bool {
        if self.pts < 2 {
            return false;
        }
        if !self.emitted {
            self.dl.data.push(OP_PATH);
            self.dl.data.push(self.dl.body.len() as f32);
            self.dl.data.extend_from_slice(&self.dl.body);
            self.emitted = true;
        }
        true
    }
    /// A colour with the current alpha folded in: `[r, g, b, a]` as 0..255 floats.
    fn rgba(&self, c: Col) -> [f32; 4] {
        let [r, g, b, a] = c.bytes();
        [r as f32, g as f32, b as f32, a as f32 * self.alpha as f32]
    }
    pub fn fill(&mut self, c: Col) {
        if !self.send_path() {
            return;
        }
        let col = self.rgba(c);
        self.dl.data.push(OP_FILL);
        self.dl.data.extend_from_slice(&col);
    }
    pub fn fill_grad(&mut self, g: &Grad) {
        if g.stops.is_empty() || !self.send_path() {
            return;
        }
        let m = self.m;
        let head = [g.p0.0, g.p0.1, g.p0.2, g.p1.0, g.p1.1, g.p1.2, m.a, m.b, m.c, m.d, m.e, m.f];
        let stops: Vec<[f32; 5]> = g.stops.iter().map(|(t, c)| {
            let k = self.rgba(*c);
            [*t, k[0], k[1], k[2], k[3]]
        }).collect();
        self.dl.data.push(OP_FILL_GRAD);
        self.dl.data.extend(head.iter().map(|v| *v as f32));
        self.dl.data.push(stops.len() as f32);
        for s in &stops {
            self.dl.data.extend_from_slice(s);
        }
    }
    pub fn stroke(&mut self, c: Col, lw: f64) {
        if !self.send_path() {
            return;
        }
        let col = self.rgba(c);
        self.dl.data.push(OP_STROKE);
        self.dl.data.extend_from_slice(&col);
        self.dl.data.push((lw * self.m.factor()) as f32);
    }
    /// `ctx.clip()`: the replayer clips to the current path. The enclosing level gets an `OP_SAVE` (once) that its `restore`
    /// pops, so the clip ends where a canvas clip does.
    pub fn clip(&mut self) {
        if !self.saved {
            self.dl.data.push(OP_SAVE);
            self.saved = true;
        }
        if self.send_path() {
            self.dl.data.push(OP_CLIP);
        } else {
            self.dl.data.push(OP_CLIP_NONE);
        }
    }
    pub fn fill_rect_grad(&mut self, x: f64, y: f64, w: f64, h: f64, g: &Grad) {
        self.begin_path();
        self.rect(x, y, w, h);
        self.fill_grad(g);
    }
}
