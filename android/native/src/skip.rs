//! "Would a redraw show anything?" (perf lane, phone stutter). A cat at rest keeps breathing and flicking its tail, so its
//! pose differs from the last drawn one every frame while the picture moves by a fraction of a pixel. The window shows
//! the last drawn buffer until the next `render` draws, so reusing it costs nothing and looks the same.
//!
//! The pose is compared with the LAST DRAWN one (not the previous frame), so slow drift adds up and crosses the
//! threshold; every field is weighted by the lever it moves in cat units, times `DrawOpts.px` (buffer px per cat unit).

use cat_engine::{DrawOpts, Item, Pose};

/// Below this many buffer px of movement anywhere, the frame is reused for as long as it lasts.
pub const INVISIBLE_PX: f64 = 0.5;
/// Below this, a frame is reused when the last draw is younger than [`SLOW_FRAME_MS`] (~15 fps). A cat that stays where it
/// is (sitting, sleeping, grooming) gets [`IDLE_SLOW_PX`]; one that is walking or being carried only [`SLOW_PX`].
pub const SLOW_PX: f64 = 2.0;
pub const IDLE_SLOW_PX: f64 = 4.0;
pub const SLOW_FRAME_MS: f64 = 66.0;

// Lever lengths in cat units (a standing cat is ~100 tall): how far one unit of the field moves a drawn point.
const POS: f64 = 1.0; // already cat units
const ANGLE: f64 = 60.0; // radians over a limb or the tail
const HEAD_ANGLE: f64 = 30.0; // radians over the head's radius
const UNIT: f64 = 12.0; // 0..1 face parameters (eye, mouth)
const SQUASH: f64 = 100.0; // the body's height
const ALPHA: f64 = 20.0; // 0..1 opacity: a few buffer px of fade is the first visible change
const FX_PHASE: f64 = 100.0; // `frac01(phase)` carries an effect particle across ~100 units

/// The largest on-screen movement, in buffer px, between two poses drawn with the same options. `fx` says whether the
/// effect layers are on.
fn pose_delta_px(a: &Pose, b: &Pose, px: f64, fx: bool) -> f64 {
    let mut m = 0f64;
    let mut d = |x: f64, y: f64, w: f64| m = m.max((x - y).abs() * w);
    d(a.root.x, b.root.x, POS); d(a.root.y, b.root.y, POS); d(a.root.z, b.root.z, POS); d(a.root.pivot_y, b.root.pivot_y, POS);
    d(a.root.yaw, b.root.yaw, ANGLE); d(a.root.pitch, b.root.pitch, ANGLE); d(a.root.roll, b.root.roll, ANGLE);
    d(a.root.squash, b.root.squash, SQUASH);
    for (p, q) in [(&a.pelvis, &b.pelvis), (&a.chest, &b.chest)] {
        d(p.x, q.x, POS); d(p.y, q.y, POS); d(p.z, q.z, POS); d(p.roll, q.roll, ANGLE);
    }
    let (h, g) = (&a.head, &b.head);
    d(h.x, g.x, POS); d(h.y, g.y, POS); d(h.z, g.z, POS);
    d(h.yaw, g.yaw, HEAD_ANGLE); d(h.pitch, g.pitch, HEAD_ANGLE); d(h.roll, g.roll, HEAD_ANGLE);
    for (p, q) in [(&a.ear_l, &b.ear_l), (&a.ear_r, &b.ear_r)] {
        d(p.pitch, q.pitch, HEAD_ANGLE); d(p.splay, q.splay, HEAD_ANGLE);
    }
    for (p, q) in [(&a.leg_fl, &b.leg_fl), (&a.leg_fr, &b.leg_fr), (&a.leg_bl, &b.leg_bl), (&a.leg_br, &b.leg_br)] {
        d(p.x, q.x, POS); d(p.y, q.y, POS); d(p.z, q.z, POS); d(p.curl, q.curl, ANGLE);
    }
    let (t, u) = (&a.tail, &b.tail);
    d(t.lift, u.lift, ANGLE); d(t.side, u.side, ANGLE); d(t.curl_up, u.curl_up, ANGLE); d(t.curl_side, u.curl_side, ANGLE);
    d(t.wave, u.wave, ANGLE); d(t.ground, u.ground, UNIT);
    // The wave is `wave * sin(phase + ..)`: a phase step only moves the tail by its amplitude.
    d(t.phase, u.phase, ANGLE * t.wave.abs().max(u.wave.abs()));
    let (e, f) = (&a.eyes, &b.eyes);
    d(e.open, f.open, UNIT); d(e.look_x, f.look_x, UNIT); d(e.look_y, f.look_y, UNIT); d(e.happy, f.happy, UNIT); d(e.dizzy, f.dizzy, UNIT);
    d(e.phase, f.phase, UNIT * e.dizzy.abs().max(f.dizzy.abs())); // only the dizzy spiral reads it
    d(a.mouth.open, b.mouth.open, UNIT);
    d(a.spinner.alpha, b.spinner.alpha, ALPHA);
    d(a.spinner.phase, b.spinner.phase, FX_PHASE * a.spinner.alpha.abs().max(b.spinner.alpha.abs()));
    d(a.shadow.alpha, b.shadow.alpha, ALPHA); d(a.shadow.scale, b.shadow.scale, SQUASH);
    let (x, y) = (&a.fx, &b.fx);
    for (p, q) in [(x.zzz, y.zzz), (x.hearts, y.hearts), (x.stars, y.stars), (x.impact_l, y.impact_l), (x.impact_r, y.impact_r), (x.purr, y.purr), (x.meow, y.meow)] {
        d(p, q, ALPHA);
    }
    d(x.loud, y.loud, ALPHA); d(x.boil, y.boil, SQUASH);
    // The effect layers draw only above 0.01, and then animate by `phase`.
    let live = |p: &Pose| fx && [p.fx.zzz, p.fx.hearts, p.fx.stars, p.fx.impact_l, p.fx.impact_r, p.fx.purr, p.fx.meow].iter().any(|v| *v > 0.01);
    if live(a) || live(b) {
        d(x.phase, y.phase, FX_PHASE);
    }
    m * px
}

fn same_options(a: &DrawOpts, b: &DrawOpts) -> bool {
    a.view == b.view && a.coat == b.coat && a.scale == b.scale && a.px == b.px && a.outline == b.outline && a.shadow == b.shadow && a.bones == b.bones && a.fx == b.fx
}

/// The largest on-screen movement in buffer px between two cats drawn with the same options (the pose and the position).
pub fn cat_delta_px(p0: &Pose, o0: &DrawOpts, p1: &Pose, o1: &DrawOpts, dpr: f64) -> f64 {
    let moved = ((o0.x - o1.x).abs().max((o0.y - o1.y).abs())) * dpr;
    moved.max(pose_delta_px(p0, p1, o1.px, o1.fx))
}

/// True when drawing `now` would look the same as the picture of `last` that is on screen. `dpr` is buffer px per CSS px,
/// `age_ms` the time since `last` was drawn. Yarn and ripples are compared exactly.
pub fn looks_the_same(last: &Item, now: &Item, dpr: f64, age_ms: f64) -> bool {
    let (Item::Cat(p0, o0), Item::Cat(p1, o1)) = (last, now) else { return last == now };
    if !same_options(o0, o1) {
        return false;
    }
    let at_rest = (o0.x - o1.x).abs().max((o0.y - o1.y).abs()) * dpr < INVISIBLE_PX;
    let delta = cat_delta_px(p0, o0, p1, o1, dpr);
    delta < INVISIBLE_PX || (delta < if at_rest { IDLE_SLOW_PX } else { SLOW_PX } && age_ms < SLOW_FRAME_MS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cat_engine::Rect;

    fn cat(pose: Pose, x: f64) -> Item {
        let view = Rect { x0: 0.0, y0: 0.0, x1: 200.0, y1: 200.0 };
        Item::Cat(pose, DrawOpts { x, y: 90.0, view, coat: "mochi".into(), scale: 1.0, px: 1.5, outline: true, shadow: true, bones: false, fx: true })
    }

    #[test]
    fn a_breath_is_skipped_a_step_or_a_wagging_tail_is_not() {
        let rest = Pose::rest();
        let mut breath = rest.clone();
        breath.chest.y += 0.2; // 0.2 units * 1.5 px = 0.3 px
        assert!(looks_the_same(&cat(rest.clone(), 50.0), &cat(breath, 50.0), 1.5, 500.0));
        let mut step = rest.clone();
        step.chest.y += 0.6; // 0.9 px: only inside the 15 fps window
        assert!(looks_the_same(&cat(rest.clone(), 50.0), &cat(step.clone(), 50.0), 1.5, 30.0));
        assert!(!looks_the_same(&cat(rest.clone(), 50.0), &cat(step.clone(), 50.0), 1.5, 80.0));
        let mut sway = rest.clone();
        sway.chest.y += 2.0; // 3 px: a resting cat may redraw at 15 fps, a walking one may not
        assert!(looks_the_same(&cat(rest.clone(), 50.0), &cat(sway.clone(), 50.0), 1.5, 30.0));
        assert!(!looks_the_same(&cat(rest.clone(), 50.0), &cat(sway, 51.0), 1.5, 30.0));
        assert!(!looks_the_same(&cat(rest.clone(), 50.0), &cat(rest.clone(), 53.0), 1.5, 10.0), "the cat moved 4.5 px");
        let mut wag = rest.clone();
        wag.tail.wave = 0.3;
        wag.tail.phase = 1.0;
        assert!(!looks_the_same(&cat(rest.clone(), 50.0), &cat(wag.clone(), 50.0), 1.5, 10.0));
        let mut phase_only = wag.clone();
        phase_only.tail.phase += 0.01;
        assert!(looks_the_same(&cat(wag, 50.0), &cat(phase_only, 50.0), 1.5, 10.0), "0.01 rad of a 0.3 wave is ~0.3 px");
    }
}
