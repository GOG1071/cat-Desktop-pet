//! The same Canvas2D-shaped layer as `canvas.rs`, but recording into a vello `Scene` (cargo feature `gpu`). The API is
//! identical (the other render modules are compiled a second time over this file, see `mod.rs`), so the whole cat drawing runs unchanged. Differences:
//! `clip()` pushes a vello clip layer (popped by the matching `restore`), gradients are peniko two-point radials, and nothing
//! is rasterised here: `Scene` is encoded and the GPU does the pixels.

use super::coat::Col;
use vello::kurbo::{Affine, BezPath, Cap, Join, Stroke};
use vello::peniko::{Blob, Fill, Gradient, InterpolationAlphaSpace, ImageAlphaType, ImageBrush, ImageData, ImageFormat};
use vello::Scene;

fn vcolor(c: Col) -> vello::peniko::Color {
    let [r, g, b, a] = c.bytes();
    vello::peniko::Color::from_rgba8(r, g, b, a)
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
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
    pub fn factor(&self) -> f64 {
        self.a.hypot(self.b)
    }
    fn affine(&self) -> Affine {
        Affine::new([self.a, self.b, self.c, self.d, self.e, self.f])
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
    layers: usize,
}

pub struct Cx<'a> {
    scene: &'a mut Scene,
    pub m: Aff,
    pub alpha: f64,
    layers: usize,
    stack: Vec<Saved>,
    path: BezPath,
    has_pt: bool,
}

impl<'a> Cx<'a> {
    pub fn new(scene: &'a mut Scene, m: Aff) -> Self {
        Cx { scene, m, alpha: 1.0, layers: 0, stack: Vec::new(), path: BezPath::new(), has_pt: false }
    }
    pub fn save(&mut self) {
        self.stack.push(Saved { m: self.m, alpha: self.alpha, layers: self.layers });
    }
    pub fn restore(&mut self) {
        let s = self.stack.pop().expect("restore without save");
        while self.layers > s.layers {
            self.scene.pop_layer();
            self.layers -= 1;
        }
        self.m = s.m;
        self.alpha = s.alpha;
    }
    /// Composites `src` with its top-left at device pixel (`x`, `y`), ignoring the matrix and the clip (the toast bitmap).
    /// tiny-skia pixels are premultiplied RGBA8, which is what the image brush is told.
    pub fn draw_pixmap(&mut self, x: i32, y: i32, src: tiny_skia::PixmapRef, paint: &tiny_skia::PixmapPaint) {
        let image = ImageData {
            data: Blob::from(src.data().to_vec()),
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::AlphaPremultiplied,
            width: src.width(),
            height: src.height(),
        };
        let brush = ImageBrush::new(image).with_alpha(paint.opacity);
        self.scene.draw_image(&brush, Affine::translate((x as f64, y as f64)));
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
        self.path = BezPath::new();
        self.has_pt = false;
    }
    pub fn move_to(&mut self, x: f64, y: f64) {
        let p = self.m.apply(x, y);
        self.path.move_to(p);
        self.has_pt = true;
    }
    pub fn line_to(&mut self, x: f64, y: f64) {
        if !self.has_pt {
            return self.move_to(x, y);
        }
        let p = self.m.apply(x, y);
        self.path.line_to(p);
    }
    pub fn quad_to(&mut self, cx: f64, cy: f64, x: f64, y: f64) {
        if !self.has_pt {
            self.move_to(cx, cy);
        }
        let (c, p) = (self.m.apply(cx, cy), self.m.apply(x, y));
        self.path.quad_to(c, p);
    }
    pub fn cubic_to(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64) {
        if !self.has_pt {
            self.move_to(x1, y1);
        }
        let (a, b, c) = (self.m.apply(x1, y1), self.m.apply(x2, y2), self.m.apply(x, y));
        self.path.curve_to(a, b, c);
    }
    pub fn close_path(&mut self) {
        if self.has_pt {
            self.path.close_path();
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

    fn col(&self, c: Col) -> vello::peniko::Color {
        vcolor(c.scaled(self.alpha))
    }
    pub fn fill(&mut self, c: Col) {
        if self.path.elements().is_empty() {
            return;
        }
        let color = self.col(c);
        self.scene.fill(Fill::NonZero, Affine::IDENTITY, color, None, &self.path);
    }
    pub fn fill_grad(&mut self, g: &Grad) {
        if self.path.elements().is_empty() {
            return;
        }
        let grad = self.gradient(g);
        self.scene.fill(Fill::NonZero, Affine::IDENTITY, &grad, Some(self.m.affine()), &self.path);
    }
    fn gradient(&self, g: &Grad) -> Gradient {
        let stops: Vec<(f32, vello::peniko::Color)> = g.stops.iter().map(|(t, c)| (*t, vcolor(*c))).collect();
        Gradient::new_two_point_radial((g.p0.0, g.p0.1), g.p0.2 as f32, (g.p1.0, g.p1.1), g.p1.2 as f32)
            .with_interpolation_alpha_space(InterpolationAlphaSpace::Unpremultiplied) // HTML canvas (the goldens) and tiny-skia
            .with_stops(stops.as_slice())
            .multiply_alpha(self.alpha as f32)
    }
    pub fn stroke(&mut self, c: Col, lw: f64) {
        if self.path.elements().is_empty() {
            return;
        }
        let color = self.col(c);
        let st = Stroke::new(lw * self.m.factor()).with_caps(Cap::Round).with_join(Join::Round);
        self.scene.stroke(&st, Affine::IDENTITY, color, None, &self.path);
    }
    /// `ctx.clip()`: a vello clip layer over the current path, popped by the `restore` of the enclosing `save`.
    pub fn clip(&mut self) {
        self.scene.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &self.path);
        self.layers += 1;
    }
    pub fn fill_rect_grad(&mut self, x: f64, y: f64, w: f64, h: f64, g: &Grad) {
        self.begin_path();
        self.rect(x, y, w, h);
        self.fill_grad(g);
    }
}
