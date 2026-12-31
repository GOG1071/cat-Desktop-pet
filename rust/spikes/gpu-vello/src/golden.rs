//! `golden --file cat/<name>.png [--out DIR] [--aa area|msaa8|msaa16]`: draws that golden's cat with vello and compares with the
//! golden PNG using the metric of cat-engine/tests/render_golden.rs (share of pixels with a channel delta > 24 in premultiplied
//! RGBA, alpha IoU with one pixel of slack). Writes golden | ours | 4x diff, over mid grey, as a PNG.

use crate::flag;
use cat_engine::{DrawOpts, Item, Pose, Rect};
use gpu_vello_spike::{demo, gpu::{aa_from, Gpu}, render};
use std::path::PathBuf;
use tiny_skia::Pixmap;
use vello::util::RenderContext;
use vello::Scene;

fn f(v: &serde_json::Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or_else(|| panic!("manifest: missing number {k}"))
}

struct Stats {
    over: f64,
    iou: f64,
}

fn compare(ours: &Pixmap, gold: &Pixmap) -> Stats {
    let (w, h) = (ours.width() as i64, ours.height() as i64);
    let over = ours
        .pixels()
        .iter()
        .zip(gold.pixels())
        .filter(|(a, b)| [a.red().abs_diff(b.red()), a.green().abs_diff(b.green()), a.blue().abs_diff(b.blue()), a.alpha().abs_diff(b.alpha())].iter().any(|x| *x > 24))
        .count();
    let mask = |p: &Pixmap, x: i64, y: i64| x >= 0 && y >= 0 && x < w && y < h && p.pixel(x as u32, y as u32).unwrap().alpha() >= 1;
    let near = |p: &Pixmap, x: i64, y: i64| (-1..=1).any(|dy| (-1..=1).any(|dx| mask(p, x + dx, y + dy)));
    let (mut shared, mut total) = (0usize, 0usize);
    for y in 0..h {
        for x in 0..w {
            for (p, q) in [(ours, gold), (gold, ours)] {
                if mask(p, x, y) {
                    total += 1;
                    shared += near(q, x, y) as usize;
                }
            }
        }
    }
    Stats { over: over as f64 / ours.pixels().len() as f64, iou: if total == 0 { 1.0 } else { shared as f64 / total as f64 } }
}

/// RGBA8 bytes as a premultiplied pixmap (`premult` true) or straight-alpha bytes premultiplied here.
fn pixmap(bytes: &[u8], w: u32, h: u32, premult: bool) -> Pixmap {
    let mut pm = Pixmap::new(w, h).unwrap();
    for (d, s) in pm.pixels_mut().iter_mut().zip(bytes.chunks_exact(4)) {
        let a = s[3];
        let c = |v: u8| if premult { v.min(a) } else { ((v as u32 * a as u32 + 127) / 255) as u8 };
        *d = tiny_skia::PremultipliedColorU8::from_rgba(c(s[0]), c(s[1]), c(s[2]), a).unwrap();
    }
    pm
}

fn over_grey(p: tiny_skia::PremultipliedColorU8, bg: u8) -> [u8; 3] {
    let k = 255 - p.alpha() as u32;
    [p.red(), p.green(), p.blue()].map(|c| (c as u32 + bg as u32 * k / 255).min(255) as u8)
}

pub fn run(args: &[String]) {
    let file: String = flag(args, "--file", "cat/siamese_walk_px2_on.png".to_string());
    let out: String = flag(args, "--out", String::new());
    let aa = aa_from(&flag(args, "--aa", "area".to_string()));
    let m = demo::manifest();
    let e = m["entries"].as_array().unwrap().iter().find(|e| e["file"] == file.as_str()).unwrap_or_else(|| panic!("{file} not in manifest"));
    let pose: Pose = serde_json::from_value(m["poses"][e["pose"].as_str().unwrap()].clone()).unwrap();
    let (w, h) = (e["width"].as_u64().unwrap() as u32, e["height"].as_u64().unwrap() as u32);
    let o = DrawOpts {
        x: 0.0,
        y: 0.0,
        view: Rect { x0: -1e9, y0: -1e9, x1: 1e9, y1: 1e9 },
        coat: e["coat"].as_str().unwrap().to_string(),
        scale: f(e, "scale"),
        px: f(e, "px"),
        outline: e["outline"].as_bool().unwrap(),
        shadow: e["shadow"].as_bool().unwrap(),
        bones: false,
        fx: true,
    };
    let px = o.px;
    let mut gpu = Gpu::new(RenderContext::new(), None, aa);
    let (tex, view) = gpu.target(w, h);
    let mut scene = Scene::new();
    render::draw_item(&mut scene, &Item::Cat(pose, o), (f(&e["view"], "x0"), f(&e["view"], "y0")), px);
    gpu.render(&scene, &view, w, h);
    let bytes = gpu.read(&tex, w, h);
    let gold = Pixmap::load_png(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cat-engine/tests/golden").join(&file)).expect("golden png");
    let (pre, straight) = (pixmap(&bytes, w, h, true), pixmap(&bytes, w, h, false));
    let (sp, ss) = (compare(&pre, &gold), compare(&straight, &gold));
    println!("  premultiplied reading: {:.3}% over, IoU {:.4}; straight reading: {:.3}% over, IoU {:.4}", sp.over * 100.0, sp.iou, ss.over * 100.0, ss.iou);
    let (best, label) = if sp.over <= ss.over { (&pre, "premultiplied") } else { (&straight, "straight") };
    let s = if sp.over <= ss.over { sp } else { ss };
    println!("golden {file} {w}x{h} aa={aa:?}: output read as {label}: pixels delta>24 = {:.3}% (tolerance 0.5%), alpha IoU = {:.4} (min 0.98)", s.over * 100.0, s.iou);
    if !out.is_empty() {
        let mut img = vec![0u8; (w * 3 * h * 3) as usize];
        for y in 0..h {
            for x in 0..w {
                let (a, b) = (gold.pixel(x, y).unwrap(), best.pixel(x, y).unwrap());
                let d = [a.red().abs_diff(b.red()), a.green().abs_diff(b.green()), a.blue().abs_diff(b.blue()), a.alpha().abs_diff(b.alpha())].into_iter().max().unwrap();
                let dv = (d as u32 * 4).min(255) as u8;
                for (i, px3) in [over_grey(a, 128), over_grey(b, 128), [dv, dv, dv]].iter().enumerate() {
                    let o = (((y * w * 3) + (i as u32 * w) + x) * 3) as usize;
                    img[o..o + 3].copy_from_slice(px3);
                }
            }
        }
        let name = file.replace('/', "_");
        let file = std::fs::File::create(PathBuf::from(&out).join(name)).unwrap();
        let mut enc = png::Encoder::new(file, w * 3, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&img).unwrap();
    }
}
