//! A reference interpreter of the display list (`render/canvas_dl.rs`) over tiny-skia: what the Android replayer does with
//! `android.graphics.Canvas`, done with the engine's own CPU rasteriser. The goldens run through it, so the recorder (the
//! drawing calls, the path and colour encoding, clip and save nesting, gradient matrix) is proven without a device.
//! It does NOT prove Android's rasteriser agrees with tiny-skia (anti-aliasing, gradient interpolation): see the doc of
//! `canvas_dl.rs` and the report for the known gaps.

use cat_engine::render::dlist::*;
use tiny_skia::{FillRule, GradientStop, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, PixmapMut, Point, RadialGradient, Shader, SpreadMode, Stroke, Transform};

struct Reader<'a> {
    d: &'a [f32],
    i: usize,
}

impl Reader<'_> {
    fn f(&mut self) -> f32 {
        let v = self.d[self.i];
        self.i += 1;
        v
    }
    fn n(&mut self) -> usize {
        self.f() as usize
    }
}

fn color(r: f32, g: f32, b: f32, a: f32) -> tiny_skia::Color {
    let c = |v: f32| (v.round().clamp(0.0, 255.0)) as u8;
    let mut col = tiny_skia::Color::from_rgba8(c(r), c(g), c(b), 255);
    col.set_alpha((a / 255.0).clamp(0.0, 1.0));
    col
}

fn paint(shader: Shader<'static>) -> Paint<'static> {
    let mut p = Paint::default();
    p.shader = shader;
    p.anti_alias = true;
    p
}

fn build(body: &[f32]) -> Option<Path> {
    let mut r = Reader { d: body, i: 0 };
    let mut pb = PathBuilder::new();
    while r.i < body.len() {
        match r.f() {
            v if v == V_MOVE => pb.move_to(r.f(), r.f()),
            v if v == V_LINE => pb.line_to(r.f(), r.f()),
            v if v == V_QUAD => pb.quad_to(r.f(), r.f(), r.f(), r.f()),
            v if v == V_CUBIC => pb.cubic_to(r.f(), r.f(), r.f(), r.f(), r.f(), r.f()),
            v if v == V_CLOSE => pb.close(),
            v => panic!("unknown path verb {v}"),
        }
    }
    pb.finish()
}

/// Draws `data` (one recorded frame) onto `pm`, which the caller cleared.
pub fn replay(data: &[f32], pm: &mut PixmapMut) {
    assert_eq!(data[0], VERSION, "display list version");
    let (w, h) = (pm.width(), pm.height());
    let mut r = Reader { d: data, i: 1 };
    let mut path: Option<Path> = None;
    let mut clip: Option<Mask> = None;
    let mut stack: Vec<Option<Mask>> = Vec::new();
    while r.i < data.len() {
        let op = r.f();
        if op == OP_SAVE {
            stack.push(clip.clone());
        } else if op == OP_RESTORE {
            clip = stack.pop().expect("OP_RESTORE without OP_SAVE");
        } else if op == OP_PATH {
            let n = r.n();
            path = build(&data[r.i..r.i + n]);
            r.i += n;
        } else if op == OP_FILL {
            let p = paint(Shader::SolidColor(color(r.f(), r.f(), r.f(), r.f())));
            if let Some(path) = &path {
                pm.fill_path(path, &p, FillRule::Winding, Transform::identity(), clip.as_ref());
            }
        } else if op == OP_STROKE {
            let p = paint(Shader::SolidColor(color(r.f(), r.f(), r.f(), r.f())));
            let st = Stroke { width: r.f(), line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
            if let Some(path) = &path {
                pm.stroke_path(path, &p, &st, Transform::identity(), clip.as_ref());
            }
        } else if op == OP_FILL_GRAD {
            let g: Vec<f32> = (0..12).map(|_| r.f()).collect();
            let stops = (0..r.n()).map(|_| GradientStop::new(r.f(), color(r.f(), r.f(), r.f(), r.f()))).collect();
            let sh = RadialGradient::new(
                Point::from_xy(g[0], g[1]),
                g[2],
                Point::from_xy(g[3], g[4]),
                g[5],
                stops,
                SpreadMode::Pad,
                Transform::from_row(g[6], g[7], g[8], g[9], g[10], g[11]),
            );
            if let (Some(sh), Some(path)) = (sh, &path) {
                pm.fill_path(path, &paint(sh), FillRule::Winding, Transform::identity(), clip.as_ref());
            }
        } else if op == OP_CLIP {
            let path = path.as_ref().expect("OP_CLIP without a path");
            clip = Some(match clip.take() {
                None => {
                    let mut m = Mask::new(w, h).unwrap();
                    m.fill_path(path, FillRule::Winding, true, Transform::identity());
                    m
                }
                Some(mut m) => {
                    m.intersect_path(path, FillRule::Winding, true, Transform::identity());
                    m
                }
            });
        } else if op == OP_CLIP_NONE {
            clip = Some(Mask::new(w, h).unwrap());
        } else {
            panic!("unknown display list op {op} at {}", r.i - 1);
        }
    }
}
