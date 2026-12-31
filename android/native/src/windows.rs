//! Window records (contract A2 `nativeStep`, A4): one record per window, the item's own box in physical px with no
//! margin (Kotlin adds it). Window ids: cat `i` is `2*i`, its yarn ball `2*i + 1`.
//!
//! `Frame.items` is sorted back to front and does not say which pet an item belongs to, so items are matched to pets by
//! `World::probe()` positions (the cat's ground point and the ball's x/y/z are the same f64 the item was built from).
//! `Frame.dirty` is in pet order: ripples first, then per pet the cat box and (yarn on) the yarn box, the toast last.

use cat_engine::world::Probe;
use cat_engine::{Frame, Item, Rect};

/// One window: its id, its box in physical px, and the item drawn in it.
#[derive(Debug, Clone)]
pub struct Rec {
    pub id: i32,
    /// `[x0, y0, x1, y1]` physical px.
    pub rect: [f64; 4],
    pub item: Item,
}

fn scaled(r: &Rect, density: f64) -> [f64; 4] {
    [r.x0 * density, r.y0 * density, r.x1 * density, r.y1 * density]
}

/// Builds the records of one frame. `density` maps engine CSS px to physical px; `buffer_scale` is the A4 buffer scale
/// `min(density, renderScaleCap)`, which becomes the cat's `px` (the number the bench measured, A8).
pub fn records(frame: Frame, probe: &[Probe], density: f64, buffer_scale: f64) -> Result<Vec<Rec>, String> {
    if frame.items.is_empty() {
        return Ok(Vec::new());
    }
    let ripples = frame.items.iter().filter(|i| matches!(i, Item::Ripple(_))).count();
    let yarn_on = frame.items.iter().any(|i| matches!(i, Item::Yarn(..)));
    let stride = if yarn_on { 2 } else { 1 };
    let need = ripples + probe.len() * stride;
    if frame.dirty.len() < need {
        return Err(format!("frame has {} dirty boxes for {} pets (need {need})", frame.dirty.len(), probe.len()));
    }
    let mut items: Vec<Option<Item>> = frame.items.into_iter().filter(|i| !matches!(i, Item::Ripple(_))).map(Some).collect();
    let mut out = Vec::with_capacity(probe.len() * stride);
    for (i, p) in probe.iter().enumerate() {
        let at = ripples + i * stride;
        let cat = take(&mut items, |it| matches!(it, Item::Cat(_, o) if o.x == p.x && o.y == p.y))
            .ok_or_else(|| format!("no cat item at probe {i} ({}, {})", p.x, p.y))?;
        let cat = match cat {
            Item::Cat(pose, mut o) => {
                o.px = o.scale * buffer_scale;
                Item::Cat(pose, o)
            }
            other => other,
        };
        out.push(Rec { id: 2 * i as i32, rect: scaled(&frame.dirty[at], density), item: cat });
        if yarn_on {
            let (bx, by, bz) = p.yarn;
            let yarn = take(&mut items, |it| matches!(it, Item::Yarn(y, ..) if y.x == bx && y.y == by && y.z == bz))
                .ok_or_else(|| format!("no yarn item at probe {i}"))?;
            out.push(Rec { id: 2 * i as i32 + 1, rect: scaled(&frame.dirty[at + 1], density), item: yarn });
        }
    }
    Ok(out)
}

fn take(items: &mut [Option<Item>], pred: impl Fn(&Item) -> bool) -> Option<Item> {
    items.iter_mut().find(|s| s.as_ref().is_some_and(&pred)).and_then(|s| s.take())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cat_engine::{HostCmd, World, CAT_BOX};
    use serde_json::json;

    fn world(extra: usize) -> World {
        let mut w = World::new(7);
        w.apply(&HostCmd::Resize { w: 400.0, h: 800.0, scale: 2.5 }, 1000.0);
        w.apply(&HostCmd::Fast("b:0,0,1000,2000".into()), 1000.0);
        let extras: Vec<_> = (0..extra).map(|_| json!({"coat": "mochi", "mode": "roam", "scale": 0.0})).collect();
        w.apply(&HostCmd::Config { silent: true, config: json!({"scale": 0.5, "mode": "roam", "extraCats": extras}) }, 1000.0);
        w
    }

    #[test]
    fn one_record_per_window_in_px_and_cat_px_is_the_capped_buffer_scale() {
        for extra in [0usize, 2] {
            let mut w = world(extra);
            let mut now = 1000.0;
            let mut out = w.step(0.033, now);
            for _ in 0..5 {
                now += 33.0;
                out = w.step(0.033, now);
            }
            let probe = w.probe();
            let recs = records(out.frame, &probe, 2.5, 1.5).expect("records");
            assert_eq!(recs.len(), 2 * (1 + extra), "a cat and a yarn window per pet");
            for (i, r) in recs.iter().enumerate() {
                assert_eq!(r.id, i as i32);
            }
            let cat = &recs[0];
            let Item::Cat(_, o) = &cat.item else { panic!("window 0 is the main cat") };
            assert_eq!(o.px, o.scale * 1.5);
            let width = (cat.rect[2] - cat.rect[0]) / 2.5;
            assert!((width - (CAT_BOX[2] - CAT_BOX[0]) * o.scale).abs() < 1e-6, "cat box = CAT_BOX x scale");
            assert!(matches!(recs[1].item, Item::Yarn(..)));
        }
    }
}
