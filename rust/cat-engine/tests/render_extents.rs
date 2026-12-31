//! Every pose, effect and bubble stays inside `CAT_BOX` (contract C4.5): the host's damage rect for a cat is
//! `CAT_BOX * scale` round its ground point, so a pixel outside it would never be repainted. Drawn with outline, shadow and
//! every effect on, at px 2, on a canvas far larger than the box; the box of the non-transparent pixels is measured.

use cat_engine::render::{coat_names, draw_item};
use cat_engine::{DrawOpts, Item, Pose, Rect, CAT_BOX};
use serde_json::Value;
use std::path::PathBuf;
use tiny_skia::Pixmap;

const DPR: f64 = 2.0;
/// The canvas in CSS px and the cat's ground point on it.
const W: f64 = 800.0;
const H: f64 = 600.0;
const GROUND: (f64, f64) = (400.0, 400.0);

fn poses() -> Vec<(String, Pose)> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/manifest.json");
    let m: Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
    m["poses"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), serde_json::from_value(v.clone()).expect("pose json"))).collect()
}

/// The measured box of the pixels with any alpha, relative to the ground point, in cat units.
fn extent(pm: &Pixmap, scale: f64) -> Option<[f64; 4]> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (i, p) in pm.pixels().iter().enumerate() {
        if p.alpha() > 0 {
            let (x, y) = (i as u32 % pm.width(), i as u32 / pm.width());
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
        }
    }
    (x1 > 0).then(|| {
        let c = |v: u32, g: f64| (v as f64 / DPR - g) / scale;
        [c(x0, GROUND.0), c(y0, GROUND.1), c(x1, GROUND.0), c(y1, GROUND.1)]
    })
}

fn fx_on(p: &mut Pose, phase: f64) {
    let f = &mut p.fx;
    (f.zzz, f.hearts, f.stars, f.impact_l, f.impact_r, f.purr, f.meow, f.loud, f.boil, f.phase) = (1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.5, phase);
}

#[test]
fn every_pose_effect_and_bubble_stays_inside_cat_box() {
    let all = poses();
    let mut cases: Vec<(String, String, Pose, f64)> = Vec::new();
    for coat in coat_names() {
        for (name, pose) in &all {
            for (n, phase) in [0.0, 0.5].into_iter().enumerate() {
                let mut p = pose.clone();
                if n == 1 {
                    fx_on(&mut p, phase);
                }
                cases.push((coat.clone(), format!("{name} fx{n}"), p, 1.0));
            }
        }
    }
    // other view angles, every effect on, at a scale other than 1 (the box scales with the cat)
    for yaw in [0.0, 0.8, 1.6, 2.4, 3.2, -0.8, -1.6, -2.4] {
        for (name, pose) in &all {
            let mut p = pose.clone();
            p.root.yaw = yaw;
            fx_on(&mut p, 0.25);
            cases.push(("kitsune".into(), format!("{name} yaw {yaw}"), p.clone(), 1.0));
            cases.push(("kitsune".into(), format!("{name} yaw {yaw} x1.5"), p, 1.5));
        }
    }
    let mut worst = [0f64; 4];
    let mut outside = Vec::new();
    for (coat, label, pose, scale) in &cases {
        let mut pm = Pixmap::new((W * DPR) as u32, (H * DPR) as u32).unwrap();
        let o = DrawOpts {
            x: GROUND.0,
            y: GROUND.1,
            view: Rect { x0: -1e9, y0: -1e9, x1: 1e9, y1: 1e9 },
            coat: coat.clone(),
            scale: *scale,
            px: scale * DPR,
            outline: true,
            shadow: true,
            bones: false,
            fx: true,
        };
        draw_item(&mut pm.as_mut(), &Item::Cat(pose.clone(), o), (0.0, 0.0), DPR);
        let Some(e) = extent(&pm, *scale) else { continue };
        worst = [worst[0].min(e[0]), worst[1].min(e[1]), worst[2].max(e[2]), worst[3].max(e[3])];
        if e[0] < CAT_BOX[0] || e[1] < CAT_BOX[1] || e[2] > CAT_BOX[2] || e[3] > CAT_BOX[3] {
            outside.push(format!("{coat} / {label}: {e:?}"));
        }
    }
    println!("extents: {} renders, measured {worst:?}, CAT_BOX {CAT_BOX:?}", cases.len());
    assert!(outside.is_empty(), "{} renders leave CAT_BOX:\n{}", outside.len(), outside.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
    // the test must be able to see a leak: the drawing reaches a good part of the box
    assert!(worst[1] < -100.0 && worst[2] > 60.0, "extents look implausibly small: {worst:?}");
}
