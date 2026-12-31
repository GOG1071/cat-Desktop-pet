//! A small Canvas2D-shaped layer over tiny-skia, just the calls `rig.js` and `pet-app.js` make. Paths are transformed by the
//! current matrix when a point is ADDED (as a canvas does), so they are filled and stroked in device space with an identity
//! transform; line widths are scaled by the matrix at stroke time. Lines are always round-capped and round-joined: the JS sets
//! that before its first stroke (`rig.js:1328`, `:1555`) and never changes it.

use super::coat::Col;
use std::rc::Rc;
use tiny_skia::{
    FillRule, GradientStop, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, PixmapMut, Point, RadialGradient, Shader, SpreadMode, Stroke, Transform,
};

fn tcolor(c: Col) -> tiny_skia::Color {
    let [r, g, b, a] = c.bytes();
    tiny_skia::Color::from_rgba8(r, g, b, a)
}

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
    pub fn apply(&self, x: f64, y: f64) -> (f32, f32) {
        ((self.a * x + self.c * y + self.e) as f32, (self.b * x + self.d * y + self.f) as f32)
    }
    /// Scale factor of the matrix (the JS reads `hypot(m.a, m.b)`).
    pub fn factor(&self) -> f64 {
        self.a.hypot(self.b)
    }
    fn ts(&self) -> Transform {
        Transform::from_row(self.a as f32, self.b as f32, self.c as f32, self.d as f32, self.e as f32, self.f as f32)
    }
}

/// `createRadialGradient(x0, y0, r0, x1, y1, r1)` with colour stops at 0..1, in the matrix current when it is filled.
pub struct Grad {
    pub p0: (f64, f64, f64),
    pub p1: (f64, f64, f64),
    pub stops: Vec<(f32, Col)>,
}

struct Saved {
    m: Aff,
    alpha: f64,
    clip: Option<Rc<Mask>>,
}

pub struct Cx<'a, 'b> {
    pm: &'a mut PixmapMut<'b>,
    pub m: Aff,
    pub alpha: f64,
    clip: Option<Rc<Mask>>,
    stack: Vec<Saved>,
    pb: PathBuilder,
    path: Option<Path>,
    has_pt: bool,
}

impl<'a, 'b> Cx<'a, 'b> {
    pub fn new(pm: &'a mut PixmapMut<'b>, m: Aff) -> Self {
        Cx { pm, m, alpha: 1.0, clip: None, stack: Vec::new(), pb: PathBuilder::new(), path: None, has_pt: false }
    }
    pub fn save(&mut self) {
        self.stack.push(Saved { m: self.m, alpha: self.alpha, clip: self.clip.clone() });
    }
    pub fn restore(&mut self) {
        let s = self.stack.pop().expect("restore without save");
        self.m = s.m;
        self.alpha = s.alpha;
        self.clip = s.clip;
    }
    /// Composites `src` with its top-left at device pixel (`x`, `y`) of the target, ignoring the matrix and the clip.
    pub fn draw_pixmap(&mut self, x: i32, y: i32, src: tiny_skia::PixmapRef, paint: &tiny_skia::PixmapPaint) {
        self.pm.draw_pixmap(x, y, src, paint, Transform::identity(), None);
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

    // ---- path
    pub fn begin_path(&mut self) {
        self.pb.clear();
        self.path = None;
        self.has_pt = false;
    }
    fn open(&mut self) {
        debug_assert!(self.path.is_none(), "a path is extended after it was filled; call begin_path first");
    }
    pub fn move_to(&mut self, x: f64, y: f64) {
        self.open();
        let (px, py) = self.m.apply(x, y);
        self.pb.move_to(px, py);
        self.has_pt = true;
    }
    pub fn line_to(&mut self, x: f64, y: f64) {
        self.open();
        if !self.has_pt {
            return self.move_to(x, y);
        }
        let (px, py) = self.m.apply(x, y);
        self.pb.line_to(px, py);
    }
    pub fn quad_to(&mut self, cx: f64, cy: f64, x: f64, y: f64) {
        self.open();
        if !self.has_pt {
            self.move_to(cx, cy);
        }
        let (c, p) = (self.m.apply(cx, cy), self.m.apply(x, y));
        self.pb.quad_to(c.0, c.1, p.0, p.1);
    }
    pub fn cubic_to(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64) {
        self.open();
        if !self.has_pt {
            self.move_to(x1, y1);
        }
        let (a, b, c) = (self.m.apply(x1, y1), self.m.apply(x2, y2), self.m.apply(x, y));
        self.pb.cubic_to(a.0, a.1, b.0, b.1, c.0, c.1);
    }
    pub fn close_path(&mut self) {
        self.open();
        if self.has_pt {
            self.pb.close();
        }
    }
    /// `ctx.arc(cx, cy, r, a0, a1)` clockwise; a sweep of a full turn or more is one whole circle. Joins the current point
    /// with a line first, as a canvas does.
    pub fn arc(&mut self, cx: f64, cy: f64, r: f64, a0: f64, a1: f64) {
        self.ellipse_arc(cx, cy, r, r, 0.0, a0, a1);
    }
    /// `ctx.ellipse(cx, cy, rx, ry, rot, 0, TAU)`.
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

    fn finish(&mut self) -> Option<&Path> {
        if self.path.is_none() {
            let pb = std::mem::take(&mut self.pb);
            self.path = pb.finish();
            // keep an open builder for further segments of an unfinished path (never needed by the drawing)
        }
        self.path.as_ref()
    }

    // ---- painting
    fn paint(shader: Shader<'static>) -> Paint<'static> {
        let mut p = Paint::default();
        p.shader = shader;
        p.anti_alias = true;
        p
    }
    fn solid(&self, c: Col) -> Paint<'static> {
        let mut col = tcolor(c);
        col.set_alpha(col.alpha() * self.alpha as f32);
        Self::paint(Shader::SolidColor(col))
    }
    fn shader(&self, g: &Grad) -> Option<Paint<'static>> {
        let stops = g.stops.iter().map(|(t, c)| GradientStop::new(*t, tcolor(*c))).collect();
        let mut sh = RadialGradient::new(
            Point::from_xy(g.p0.0 as f32, g.p0.1 as f32),
            g.p0.2 as f32,
            Point::from_xy(g.p1.0 as f32, g.p1.1 as f32),
            g.p1.2 as f32,
            stops,
            SpreadMode::Pad,
            self.m.ts(),
        )?;
        sh.apply_opacity(self.alpha as f32);
        Some(Self::paint(sh))
    }
    pub fn fill(&mut self, c: Col) {
        let paint = self.solid(c);
        self.fill_with(paint);
    }
    pub fn fill_grad(&mut self, g: &Grad) {
        if let Some(paint) = self.shader(g) {
            self.fill_with(paint);
        }
    }
    fn fill_with(&mut self, paint: Paint<'static>) {
        if self.finish().is_none() {
            return;
        }
        let clip = self.clip.clone();
        let path = self.path.as_ref().unwrap();
        self.pm.fill_path(path, &paint, FillRule::Winding, Transform::identity(), clip.as_deref());
    }
    /// Strokes the current path; `lw` is in the units of the current matrix.
    pub fn stroke(&mut self, c: Col, lw: f64) {
        let paint = self.solid(c);
        let w = (lw * self.m.factor()) as f32;
        if self.finish().is_none() {
            return;
        }
        let stroke = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        let path = self.path.as_ref().unwrap();
        self.pm.stroke_path(path, &paint, &stroke, Transform::identity(), self.clip.as_deref());
    }
    /// `ctx.clip()`: intersects the clip with the current path (non-zero rule).
    pub fn clip(&mut self) {
        let (w, h) = (self.pm.width(), self.pm.height());
        if self.finish().is_none() {
            // an empty clip clips everything away
            let m = Mask::new(w, h).expect("mask");
            self.clip = Some(Rc::new(m));
            return;
        }
        let path = self.path.clone().unwrap();
        match self.clip.take() {
            None => {
                let mut m = Mask::new(w, h).expect("mask");
                m.fill_path(&path, FillRule::Winding, true, Transform::identity());
                self.clip = Some(Rc::new(m));
            }
            Some(old) => {
                let mut m = (*old).clone();
                m.intersect_path(&path, FillRule::Winding, true, Transform::identity());
                self.clip = Some(Rc::new(m));
            }
        }
    }
    pub fn fill_rect_grad(&mut self, x: f64, y: f64, w: f64, h: f64, g: &Grad) {
        self.begin_path();
        self.rect(x, y, w, h);
        self.fill_grad(g);
    }
}
