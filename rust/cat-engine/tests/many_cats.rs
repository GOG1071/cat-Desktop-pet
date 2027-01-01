//! There is no cat limit (story-mode decision 2): 25 cats step 600 frames without a panic and all 25 are drawn.
//! Prints the p95 step time per cat (information for the panel's 20-cat warning, not a gate).

use cat_engine::{HostCmd, Item, World};
use serde_json::json;
use std::time::Instant;

const CATS: usize = 25;
const FRAMES: usize = 600;

#[test]
fn twenty_five_cats_step_and_draw() {
    let mut w = World::new(7);
    let mut now = 1000.0;
    w.apply(&HostCmd::Resize { w: 1920.0, h: 1080.0, scale: 1.0 }, now);
    let coats = ["kitsune", "mochi", "calico", "ragdoll", "shorthair", "galaxy", "tuxedo", "mainecoon"];
    let extra: Vec<_> = (0..CATS - 1).map(|i| json!({ "coat": coats[i % coats.len()], "mode": "roam" })).collect();
    w.apply(&HostCmd::Config { silent: true, config: json!({ "mode": "roam", "extraCats": extra }) }, now);
    w.apply(&HostCmd::Fast("b:0,0,1920,1080".into()), now);

    let mut times = Vec::with_capacity(FRAMES);
    let mut last = None;
    for _ in 0..FRAMES {
        now += 1000.0 / 60.0;
        let t = Instant::now();
        let out = w.step(1.0 / 60.0, now);
        times.push(t.elapsed().as_secs_f64());
        last = Some(out);
    }
    let cats = last.unwrap().frame.items.iter().filter(|i| matches!(i, Item::Cat(..))).count();
    assert_eq!(cats, CATS, "every cat is drawn");
    assert_eq!(w.probe().len(), CATS, "no cat was dropped by a cap");

    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p95 = times[(FRAMES * 95 / 100).min(FRAMES - 1)];
    println!("many_cats: p95 step {:.3} ms for {CATS} cats = {:.1} us per cat", p95 * 1e3, p95 * 1e6 / CATS as f64);
}
