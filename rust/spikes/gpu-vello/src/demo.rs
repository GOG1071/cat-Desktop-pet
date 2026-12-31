//! The test scene: N cats of the README scenario (size 160% = px 1.6, dpr 1, coats and poses of the render bench).

use cat_engine::{DrawOpts, Item, Pose, Rect};
use serde_json::Value;

pub const COATS: [&str; 8] = ["siamese", "kitsune", "mochi", "calico", "ragdoll", "galaxy", "silvertabby", "tuxedo"];
const POSES: [&str; 8] = ["stand", "walk", "sit1", "sit3", "lieDown", "stand@yaw90", "walk@yaw180", "stretch"];

pub fn manifest() -> Value {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../cat-engine/tests/golden/manifest.json");
    serde_json::from_slice(&std::fs::read(p).expect("manifest.json")).expect("manifest json")
}

pub fn poses(m: &Value) -> Vec<Pose> {
    POSES.iter().map(|n| serde_json::from_value(m["poses"][*n].clone()).expect("pose json")).collect()
}

/// `n` cats on a grid over a `w` x `h` surface, drifting with `t` (seconds) so every frame is a new scene; the pose of each
/// cat changes twice a second.
pub fn cats(poses: &[Pose], n: usize, w: f64, h: f64, px: f64, t: f64) -> Vec<Item> {
    (0..n)
        .map(|i| {
            let mut pose = poses[(i + (t * 2.0) as usize) % poses.len()].clone();
            pose.fx.purr = if i % 3 == 0 { 0.6 } else { 0.0 };
            let (cols, rows) = (4.0, (n as f64 / 4.0).ceil().max(1.0));
            let x = ((i % 4) as f64 + 0.5) * w / cols + 120.0 * (t * 0.7 + i as f64).sin();
            let y = ((i / 4) as f64 + 0.5) * h / rows + 100.0 + 60.0 * (t * 0.5 + i as f64).cos();
            let o = DrawOpts {
                x,
                y,
                view: Rect { x0: 0.0, y0: 0.0, x1: w, y1: h },
                coat: COATS[i % COATS.len()].to_string(),
                scale: px,
                px,
                outline: true,
                shadow: true,
                bones: false,
                fx: true,
            };
            Item::Cat(pose, o)
        })
        .collect()
}
