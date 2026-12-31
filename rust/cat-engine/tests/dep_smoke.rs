//! One call into every crate phase 1 declares for the engine (contract C4.7), so a missing feature, a version that does
//! not resolve or an API that moved is found now, not in a lane. Each test would go red if the crate or the feature
//! the plan relies on were missing: they assert behaviour, not that the crate links.

use sha2::{Digest, Sha256};
use tiny_skia::{Color, GradientStop, Paint, Pixmap, Point, RadialGradient, Rect, SpreadMode, Transform};

/// `rig.js:993` draws a gradient from a small start circle (radius 4) to a large end circle: a two-point conical gradient
/// whose start radius is not 0. With start radius r0 the circle family is c0 + t(c1-c0) with radius r0 + t(r1-r0), so the
/// centre of the start circle sits at t = r0 / (|c1-c0| - (r1-r0)) = 0.5 here, not at the first stop (t = 0 when r0 = 0).
/// tiny-skia 0.12 must honour the start radius: the same gradient with r0 = 0 must paint that point differently.
#[test]
fn tiny_skia_two_point_conical_gradient_keeps_its_start_radius() {
    let paint_with = |r0: f32| {
        let stops = vec![GradientStop::new(0.0, Color::from_rgba8(255, 0, 0, 255)), GradientStop::new(1.0, Color::from_rgba8(0, 0, 255, 255))];
        let shader = RadialGradient::new(Point::from_xy(20.0, 32.0), r0, Point::from_xy(44.0, 32.0), 20.0, stops, SpreadMode::Pad, Transform::identity())
            .expect("two-point conical gradient");
        let mut paint = Paint::default();
        paint.shader = shader;
        let mut pm = Pixmap::new(64, 64).expect("pixmap");
        pm.fill_rect(Rect::from_xywh(0.0, 0.0, 64.0, 64.0).unwrap(), &paint, Transform::identity(), None);
        pm
    };
    let (with4, with0) = (paint_with(4.0), paint_with(0.0));
    let (a, b) = (with4.pixel(20, 32).unwrap(), with0.pixel(20, 32).unwrap());
    assert!(b.red() > 200 && b.blue() < 60, "r0 = 0 should paint the start centre with the first stop, got {b:?}");
    assert!(a.red() > 70 && a.red() < 170 && a.blue() > 100 && a.blue() < 190, "r0 = 4 should paint the start centre mid-gradient (t = 0.5), got {a:?}");
    // far outside the end circle, padding: the last stop for both
    let far = with4.pixel(62, 32).unwrap();
    assert!(far.blue() > 240 && far.red() < 15, "outside is not the last stop: {far:?}");
}

#[test]
fn tiny_skia_png_round_trip_is_lossless() {
    let mut pm = Pixmap::new(8, 8).unwrap();
    pm.fill(Color::from_rgba8(10, 200, 30, 128));
    let bytes = pm.encode_png().expect("png-format feature");
    let back = Pixmap::decode_png(&bytes).expect("decode");
    assert_eq!(pm.data(), back.data());
}

/// The toast text goes through cosmic-text; it has to find a font and shape "Segoe UI, system-ui, sans-serif".
#[test]
fn cosmic_text_shapes_a_toast_line() {
    use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping};
    let mut fs = FontSystem::new();
    assert!(fs.db().faces().count() > 0, "no font installed: cosmic-text found no face (contract C4.2 logs this and draws no text)");
    let mut buf = Buffer::new(&mut fs, Metrics::new(13.0, 17.0));
    buf.set_size(Some(400.0), Some(40.0));
    buf.set_text("Renderer: Native", &Attrs::new().family(Family::SansSerif), Shaping::Advanced, None);
    buf.shape_until_scroll(&mut fs, false);
    let glyphs: usize = buf.layout_runs().map(|r| r.glyphs.len()).sum();
    assert_eq!(glyphs, "Renderer: Native".chars().count());
}

#[test]
fn serde_json_reads_a_host_config_line() {
    let line = r#"{"silent":true,"config":{"coat":"kitsune","scale":1.6,"extraCats":[{"coat":"mochi","mode":"roam","scale":0.85},"calico"]}}"#;
    let v: serde_json::Value = serde_json::from_str(line).unwrap();
    assert_eq!(v["config"]["extraCats"][1], "calico");
    assert_eq!(v["config"]["scale"].as_f64(), Some(1.6));
}

#[test]
fn sha2_matches_the_known_sha256_of_abc() {
    let d = Sha256::digest(b"abc");
    let hex: String = d.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}
