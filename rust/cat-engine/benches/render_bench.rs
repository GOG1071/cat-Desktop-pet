//! `draw_item` time per cat (contract C4.6), release profile, one thread: p50/p95 over timed calls at px 1.6 (the README
//! scenario: size 160%, dpr 1), 2 and 3.2, for one cat and for eight (the README coats, each in its own pose, outline and
//! shadow on, fx on, drawn into a scratch pixmap of the cat's damage box as the host does). Exits non-zero when the p95 at
//! px 1.6 exceeds BUDGET_MS, so `accept-render.sh` fails on it. The budget is reported, never loosened by this lane.
//! `harness = false` (Cargo.toml): this is a plain program. `BENCH_ROUNDS` (default 40) sets the rounds per case.

use cat_engine::render::draw_item;
use cat_engine::{DrawOpts, Item, Pose, Rect, CAT_BOX};
use serde_json::Value;
use std::time::Instant;
use tiny_skia::Pixmap;

const BUDGET_MS: f64 = 0.35;
const BUDGET_PX: f64 = 1.6;
const COATS: [&str; 8] = ["siamese", "kitsune", "mochi", "calico", "ragdoll", "galaxy", "silvertabby", "tuxedo"];

fn pct(sorted: &[f64], q: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

fn main() {
    let rounds: usize = std::env::var("BENCH_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(40);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/manifest.json");
    let m: Value = serde_json::from_slice(&std::fs::read(path).expect("manifest.json")).expect("manifest json");
    // the standing and moving poses a roaming cat is mostly in
    let names = ["stand", "walk", "sit1", "sit3", "lieDown", "stand@yaw90", "walk@yaw180", "stretch"];
    let poses: Vec<Pose> = names.iter().map(|n| serde_json::from_value(m["poses"][*n].clone()).expect("pose json")).collect();
    let mut over_budget = false;
    for px in [BUDGET_PX, 2.0, 3.2] {
        // dpr 1: the cat's scale is the px
        let scale = px;
        let (w, h) = (((CAT_BOX[2] - CAT_BOX[0]) * scale).ceil() as u32, ((CAT_BOX[3] - CAT_BOX[1]) * scale).ceil() as u32);
        let mut pm = Pixmap::new(w, h).unwrap();
        let (gx, gy) = (-CAT_BOX[0] * scale, -CAT_BOX[1] * scale);
        for cats in [1usize, 8] {
            let items: Vec<Item> = (0..cats)
                .map(|i| {
                    let mut pose = poses[i % poses.len()].clone();
                    pose.fx.purr = if i % 3 == 0 { 0.6 } else { 0.0 };
                    let o = DrawOpts {
                        x: gx,
                        y: gy,
                        view: Rect { x0: 0.0, y0: 0.0, x1: w as f64, y1: h as f64 },
                        coat: COATS[i % COATS.len()].to_string(),
                        scale,
                        px,
                        outline: true,
                        shadow: true,
                        bones: false,
                        fx: true,
                    };
                    Item::Cat(pose, o)
                })
                .collect();
            for it in &items {
                draw_item(&mut pm.as_mut(), it, (0.0, 0.0), 1.0); // warm-up: allocations, caches
            }
            let mut ms = Vec::with_capacity(rounds * cats);
            for _ in 0..rounds {
                for it in &items {
                    pm.fill(tiny_skia::Color::TRANSPARENT);
                    let t = Instant::now();
                    draw_item(&mut pm.as_mut(), it, (0.0, 0.0), 1.0);
                    ms.push(t.elapsed().as_secs_f64() * 1e3);
                }
            }
            ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let (p50, p95) = (pct(&ms, 0.5), pct(&ms, 0.95));
            let gate = px == BUDGET_PX;
            let verdict = if !gate { "" } else if p95 <= BUDGET_MS { "  OK" } else { "  OVER BUDGET" };
            println!("draw_item px={px:<3} cats={cats} samples={:<4} p50={p50:.3} ms  p95={p95:.3} ms  (budget {BUDGET_MS} ms at px {BUDGET_PX}){verdict}", ms.len());
            over_budget |= gate && p95 > BUDGET_MS;
        }
    }
    if over_budget {
        eprintln!("render budget missed: p95 draw_item at px {BUDGET_PX} above {BUDGET_MS} ms per cat (contract C4.6); report, do not loosen");
        std::process::exit(1);
    }
}
