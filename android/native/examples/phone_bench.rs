//! Phone render bench (plans/android-overlay-pet phase 1). Method of rust/cat-engine/benches/render_bench.rs: same 8
//! poses and coats, `draw_item` into a scratch pixmap of the cat's damage box, per-call timing. Differences: the golden
//! manifest is embedded (the desktop bench reads a host path), no budget exit, px 1.0..3.5, plus `World::step` time.
//! One JSON line per case on stdout. `BENCH_ROUNDS` (default 40) sets the rounds per draw case, `BENCH_STEPS` (default
//! 600) the World::step frames per case.

use cat_engine::render::draw_item;
use cat_engine::{DrawOpts, HostCmd, Item, Pose, Rect, World, CAT_BOX};
use serde_json::{json, Value};
use std::time::Instant;
use tiny_skia::Pixmap;

const MANIFEST: &[u8] = include_bytes!("../../../rust/cat-engine/tests/golden/manifest.json");
const COATS: [&str; 8] = ["siamese", "kitsune", "mochi", "calico", "ragdoll", "galaxy", "silvertabby", "tuxedo"];
const PXS: [f64; 5] = [1.0, 1.5, 2.0, 2.75, 3.5];

fn pct(sorted: &[f64], q: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

fn env_usize(k: &str, d: usize) -> usize {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

fn emit(v: Value) {
    println!("{v}");
}

fn bench_draw(poses: &[Pose], rounds: usize) {
    for px in PXS {
        let scale = px; // dpr 1: the cat's scale is the px
        let (w, h) = (((CAT_BOX[2] - CAT_BOX[0]) * scale).ceil() as u32, ((CAT_BOX[3] - CAT_BOX[1]) * scale).ceil() as u32);
        let mut pm = Pixmap::new(w, h).expect("pixmap");
        let (gx, gy) = (-CAT_BOX[0] * scale, -CAT_BOX[1] * scale);
        for cats in [1usize, 4] {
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
                draw_item(&mut pm.as_mut(), it, (0.0, 0.0), 1.0); // warm-up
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
            emit(json!({"case": "draw", "px": px, "cats": cats, "samples": ms.len(),
                "p50_ms": pct(&ms, 0.5), "p95_ms": pct(&ms, 0.95), "max_ms": ms[ms.len() - 1]}));
        }
    }
}

/// `World::step` per frame on a phone-sized screen (1080x2400 px at density 2.75), Android defaults (scale 0.5, roam).
fn bench_step(steps: usize) {
    for cats in [1usize, 4] {
        let (wpx, hpx, dens) = (1080.0, 2400.0, 2.75);
        let mut world = World::new(7);
        let mut now = 1000.0;
        let cfg = |config: Value| HostCmd::Config { silent: true, config };
        let extra: Vec<Value> = COATS[1..cats].iter().map(|c| json!({"coat": c, "mode": "roam", "scale": 0.0})).collect();
        world.apply(&HostCmd::Resize { w: wpx / dens, h: hpx / dens, scale: dens }, now);
        world.apply(&HostCmd::Fast(format!("b:0,0,{wpx},{hpx}")), now);
        world.apply(&cfg(json!({"scale": 0.5, "mode": "roam", "maxFps": 30, "extraCats": extra})), now);
        let dt = 1.0 / 30.0;
        for _ in 0..60 {
            now += dt * 1e3;
            world.step(dt, now); // warm-up
        }
        let mut ms = Vec::with_capacity(steps);
        let mut items = 0usize;
        for _ in 0..steps {
            now += dt * 1e3;
            let t = Instant::now();
            let out = world.step(dt, now);
            ms.push(t.elapsed().as_secs_f64() * 1e3);
            items += out.frame.items.len();
        }
        ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        emit(json!({"case": "step", "cats": cats, "samples": ms.len(), "items_per_frame": items as f64 / steps as f64,
            "p50_ms": pct(&ms, 0.5), "p95_ms": pct(&ms, 0.95), "max_ms": ms[ms.len() - 1]}));
    }
}

fn main() {
    let m: Value = serde_json::from_slice(MANIFEST).expect("manifest json");
    let names = ["stand", "walk", "sit1", "sit3", "lieDown", "stand@yaw90", "walk@yaw180", "stretch"];
    let poses: Vec<Pose> = names.iter().map(|n| serde_json::from_value(m["poses"][*n].clone()).expect("pose json")).collect();
    bench_draw(&poses, env_usize("BENCH_ROUNDS", 40));
    bench_step(env_usize("BENCH_STEPS", 600));
}
