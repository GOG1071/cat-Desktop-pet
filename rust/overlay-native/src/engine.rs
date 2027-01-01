//! The host's view of the engine (contract C2): apply messages, step the world, draw items. `CatEngine` is the real
//! thing (`cat_engine::World` + `render`). `StubEngine` exists only because the phase-1 stubs of `World` and `draw_item`
//! panic until phases 2-3 land: it lets the headless Sway smoke exercise the whole host (`CATPET_TEST_STUB_ENGINE=1`,
//! test only, logged when set, never set by the main app).

use cat_engine::{AudioFrame, Frame, HostCmd, Item, Rect, CAT_BOX, RippleView, StepOut, ToastView, World};
use tiny_skia::PixmapMut;

pub trait Engine {
    fn apply(&mut self, cmd: &HostCmd, now_ms: f64);
    fn step(&mut self, dt: f64, now_ms: f64) -> StepOut;
    fn draw_item(&self, pm: &mut PixmapMut, item: &Item, origin: (f64, f64), dpr: f64);
    #[allow(clippy::too_many_arguments)]
    fn draw_toast(&self, pm: &mut PixmapMut, t: &ToastView, now_ms: f64, surface: (f64, f64), origin: (f64, f64), dpr: f64);
}

/// `World` + `render`, D9: the host composes what `World::step` returns.
pub struct CatEngine(pub World);

impl Engine for CatEngine {
    fn apply(&mut self, cmd: &HostCmd, now_ms: f64) {
        self.0.apply(cmd, now_ms)
    }
    fn step(&mut self, dt: f64, now_ms: f64) -> StepOut {
        self.0.step(dt, now_ms)
    }
    fn draw_item(&self, pm: &mut PixmapMut, item: &Item, origin: (f64, f64), dpr: f64) {
        cat_engine::render::draw_item(pm, item, origin, dpr)
    }
    fn draw_toast(&self, pm: &mut PixmapMut, t: &ToastView, now_ms: f64, surface: (f64, f64), origin: (f64, f64), dpr: f64) {
        cat_engine::render::draw_toast(pm, t, now_ms, surface.0, surface.1, origin, dpr)
    }
}

/// Test seam: one solid orange square, 100x100 CSS px, centred on the surface. Orange (255,128,0) shows an R/B swap.
pub struct StubEngine {
    size: (f64, f64),
}

impl StubEngine {
    pub fn new() -> StubEngine {
        StubEngine { size: (0.0, 0.0) }
    }
}

impl Default for StubEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine for StubEngine {
    fn apply(&mut self, cmd: &HostCmd, _now_ms: f64) {
        if let HostCmd::Resize { w, h, .. } = cmd {
            self.size = (*w, *h);
        }
    }
    fn step(&mut self, _dt: f64, _now_ms: f64) -> StepOut {
        let (cx, cy) = (self.size.0 / 2.0, self.size.1 / 2.0);
        let frame = Frame {
            items: vec![Item::Ripple(RippleView { x: cx, y: cy, s: 1.0, t: 0.0 })],
            toast: None,
            dirty: vec![Rect { x0: cx - 50.0, y0: cy - 50.0, x1: cx + 50.0, y1: cy + 50.0 }],
        };
        let audio = AudioFrame { enabled: false, master_gain: 1.0, loops: vec![], one_shots: vec![], stop_one_shots: vec![], hush: false };
        StepOut { frame, audio, yarn_msg: None, story_out: vec![] }
    }
    fn draw_item(&self, pm: &mut PixmapMut, item: &Item, origin: (f64, f64), dpr: f64) {
        let Item::Ripple(r) = item else { return };
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(255, 128, 0, 255);
        let (x, y) = (((r.x - 50.0 - origin.0) * dpr) as f32, ((r.y - 50.0 - origin.1) * dpr) as f32);
        if let Some(rect) = tiny_skia::Rect::from_xywh(x, y, (100.0 * dpr) as f32, (100.0 * dpr) as f32) {
            pm.fill_rect(rect, &paint, tiny_skia::Transform::identity(), None);
        }
    }
    fn draw_toast(&self, _pm: &mut PixmapMut, _t: &ToastView, _now_ms: f64, _surface: (f64, f64), _origin: (f64, f64), _dpr: f64) {}
}

/// Draws the whole frame into one scratch pixmap whose top-left is `origin` (surface CSS px). Items are already sorted
/// back to front. A cat whose `CAT_BOX` (the box `World` reports as its damage) does not touch the pixmap is skipped: without
/// that every cat was solved and traced once per damage rect (8 cats = 8 rects x 8 cats of geometry) and clipped afterwards.
/// Yarn and ripples are cheap and carry no box here, so they are always drawn and clipped by the pixmap.
pub fn draw_frame(engine: &dyn Engine, pm: &mut PixmapMut, frame: &Frame, now_ms: f64, surface: (f64, f64), origin: (f64, f64), dpr: f64) {
    let (w, h) = (pm.width() as f64 / dpr, pm.height() as f64 / dpr);
    for item in &frame.items {
        if let Item::Cat(_, o) = item {
            let s = o.scale;
            let (x0, y0, x1, y1) = (o.x + CAT_BOX[0] * s, o.y + CAT_BOX[1] * s, o.x + CAT_BOX[2] * s, o.y + CAT_BOX[3] * s);
            if x1 <= origin.0 || x0 >= origin.0 + w || y1 <= origin.1 || y0 >= origin.1 + h {
                continue;
            }
        }
        engine.draw_item(pm, item, origin, dpr);
    }
    if let Some(t) = &frame.toast {
        engine.draw_toast(pm, t, now_ms, surface, origin, dpr);
    }
}
