//! Story render (phase 4): pickups drawn with the canvas primitives, and custom coats from a spec (contract C2, C4).

use cat_engine::contract::{PickupKind, PickupView};
use cat_engine::render::{coat_names, draw_item, pickup_box};
use cat_engine::{coat_key_for_spec, DrawOpts, Item, Pose, Rect};
use serde_json::{json, Value};
use std::path::PathBuf;
use tiny_skia::Pixmap;

const W: u32 = 400;
const H: u32 = 300;
const C: (f64, f64) = (200.0, 150.0);

fn view(kind: PickupKind, r: f64, spin: f64, alpha: f64) -> PickupView {
    PickupView { x: C.0, y: C.1, r, kind, spin, alpha }
}

fn draw_pickup(p: &PickupView, dpr: f64) -> Pixmap {
    let mut pm = Pixmap::new((W as f64 * dpr) as u32, (H as f64 * dpr) as u32).unwrap();
    draw_item(&mut pm.as_mut(), &Item::Pickup(*p), (0.0, 0.0), dpr);
    pm
}

fn px(pm: &Pixmap, x: f64, y: f64, dpr: f64) -> [u8; 4] {
    let p = pm.pixel((x * dpr) as u32, (y * dpr) as u32).unwrap();
    // demultiply: the hue test wants straight colour
    let a = p.alpha().max(1) as f64 / 255.0;
    [(p.red() as f64 / a).round().min(255.0) as u8, (p.green() as f64 / a).round().min(255.0) as u8, (p.blue() as f64 / a).round().min(255.0) as u8, p.alpha()]
}

#[test]
fn pickup_draws() {
    for dpr in [1.0, 2.0] {
        let r = 18.0;
        let cash = draw_pickup(&view(PickupKind::Cash, r, 0.0, 1.0), dpr);
        let c = px(&cash, C.0, C.1, dpr);
        assert_eq!(c[3], 255, "coin centre opaque at px {dpr}");
        assert!(c[0] > 200 && c[1] > 150 && c[2] < 160, "coin centre is gold: {c:?}");
        assert_eq!(px(&cash, C.0 + 1.6 * r, C.1, dpr)[3], 0, "coin: transparent at 1.6 r");

        let gem = draw_pickup(&view(PickupKind::Gem, r, 0.0, 1.0), dpr);
        let g = px(&gem, C.0, C.1, dpr);
        assert_eq!(g[3], 255, "gem centre opaque at px {dpr}");
        assert!(g[2] > 180 && g[2] > g[0] + 60, "gem centre is blue: {g:?}");
        assert_eq!(px(&gem, C.0 + 1.6 * r, C.1, dpr)[3], 0, "gem: transparent at 1.6 r");

        // the spin squashes the face sideways: a pixel beside a coin seen edge-on is empty
        let edge = draw_pickup(&view(PickupKind::Cash, r, std::f64::consts::FRAC_PI_2, 1.0), dpr);
        assert_eq!(px(&edge, C.0 + 0.6 * r, C.1, dpr)[3], 0, "edge-on coin is narrow");

        for kind in [PickupKind::Cash, PickupKind::Gem] {
            let gone = draw_pickup(&view(kind, r, 0.3, 0.0), dpr);
            assert!(gone.pixels().iter().all(|p| p.alpha() == 0), "alpha 0 draws nothing");
            let half = draw_pickup(&view(kind, r, 0.0, 0.5), dpr);
            let a = px(&half, C.0, C.1, dpr)[3];
            assert!((120..=135).contains(&a), "alpha 0.5 fades the centre: {a}");
        }
    }
}

#[test]
fn pickup_in_box() {
    // the largest scale: global size 3.2 on a 16 px base
    let r = 16.0 * 3.2;
    for dpr in [1.0, 2.0] {
        for kind in [PickupKind::Cash, PickupKind::Gem] {
            for spin in [0.0, 0.4, 1.0, 1.5708, 2.5, 3.1416] {
                let p = view(kind, r, spin, 1.0);
                let pm = draw_pickup(&p, dpr);
                let b = pickup_box(&p);
                let mut seen = 0;
                for (i, q) in pm.pixels().iter().enumerate() {
                    if q.alpha() == 0 {
                        continue;
                    }
                    seen += 1;
                    let (x, y) = ((i as u32 % pm.width()) as f64 / dpr, (i as u32 / pm.width()) as f64 / dpr);
                    assert!(x >= b[0] - 1.0 / dpr && x <= b[2] && y >= b[1] - 1.0 / dpr && y <= b[3], "{kind:?} spin {spin}: pixel ({x},{y}) outside {b:?}");
                }
                assert!(seen > 100, "{kind:?} spin {spin}: drawn");
            }
        }
    }
}

fn cat_pose() -> Pose {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/manifest.json");
    let m: Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
    let (_, v) = m["poses"].as_object().unwrap().iter().next().unwrap();
    serde_json::from_value(v.clone()).expect("pose json")
}

fn render_cat(coat: &str) -> Pixmap {
    let mut pm = Pixmap::new(W * 2, H * 2).unwrap();
    let o = DrawOpts {
        x: C.0,
        y: 240.0,
        view: Rect { x0: 0.0, y0: 0.0, x1: W as f64, y1: H as f64 },
        coat: coat.to_string(),
        scale: 1.0,
        px: 2.0,
        outline: false,
        shadow: false,
        bones: false,
        fx: false,
    };
    draw_item(&mut pm.as_mut(), &Item::Cat(cat_pose(), o), (0.0, 0.0), 2.0);
    pm
}

fn coats() -> Value {
    serde_json::from_str::<Value>(include_str!("../assets/coats.json")).unwrap()["coats"].clone()
}

fn palette_of(coat: &str) -> Value {
    let c = &coats()[coat];
    let mut m = serde_json::Map::new();
    for k in ["fur", "rim", "shadeTop", "shadeBot", "innerEar", "nose", "blush"] {
        m.insert(k.to_string(), c.get(k).cloned().unwrap_or(Value::Null));
    }
    Value::Object(m)
}

/// A fur pixel on the torso, below the head patches: mid-width, three quarters down the cat.
fn bbox_centre(pm: &Pixmap) -> (u32, u32) {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (i, p) in pm.pixels().iter().enumerate() {
        if p.alpha() > 0 {
            let (x, y) = (i as u32 % pm.width(), i as u32 / pm.width());
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    ((x0 + x1) / 2, y0 + (y1 - y0) * 3 / 4)
}

#[test]
fn spec_coat_recolours() {
    let key = coat_key_for_spec(&json!({"base": "calico", "palette": palette_of("black")})).expect("registers");
    assert!(key.starts_with("spec:") && key.len() == 5 + 16, "{key}");
    assert!(!coat_names().contains(&key), "the built-in list is unchanged");
    let spec = render_cat(&key);
    let black = render_cat("black");
    let calico = render_cat("calico");
    if let Ok(d) = std::env::var("STORY_CAPTURE_DIR") {
        for (n, pm) in [("spec-calico-black", &spec), ("black", &black), ("calico", &calico)] {
            pm.save_png(std::path::Path::new(&d).join(format!("{n}.png"))).unwrap();
        }
    }
    let (cx, cy) = bbox_centre(&black);
    let at = |pm: &Pixmap| pm.pixel(cx, cy).unwrap();
    let (s, b) = (at(&spec), at(&black));
    assert_eq!(s.alpha(), 255);
    for (a, c, n) in [(s.red(), b.red(), "r"), (s.green(), b.green(), "g"), (s.blue(), b.blue(), "b")] {
        assert!((a as i32 - c as i32).abs() <= 2, "body centre {n}: spec {a} vs black {c}");
    }
    assert!(s.red() < 30, "the fur is black, not calico white: {}", s.red());
    // the calico patches are still drawn: the spec cat is not the plain black cat
    let diff = spec.pixels().iter().zip(black.pixels()).filter(|(a, b)| a != b).count();
    assert!(diff > 300, "patches still drawn: {diff} pixels differ from plain black");
    // and it is not the calico cat either
    assert!(spec.pixels().iter().zip(calico.pixels()).filter(|(a, b)| a != b).count() > 300);
}

#[test]
fn spec_same_key_once() {
    let spec = json!({"base": "mochi", "palette": {"fur": "#112233"}});
    let (a, b) = (coat_key_for_spec(&spec).unwrap(), coat_key_for_spec(&spec).unwrap());
    assert_eq!(a, b);
    let other = coat_key_for_spec(&json!({"base": "mochi", "palette": {"fur": "#112234"}})).unwrap();
    assert_ne!(a, other);
    assert!(std::ptr::eq(cat_engine::render::coat(&a), cat_engine::render::coat(&b)));
}

#[test]
fn spec_bad_input_refused() {
    let bad = |spec: Value| {
        let r = std::panic::catch_unwind(|| coat_key_for_spec(&spec));
        assert!(matches!(r, Ok(Err(_))), "expected Err without panic for {spec}: {r:?}");
    };
    bad(json!({"base": "nope", "palette": {}}));
    bad(json!({"palette": {}}));
    for c in ["#12", "banana", "#ééé", "#é12345", "rgb(1)", "rgba(1,2)", "#12345g", "rgb(1,2,x)", ""] {
        bad(json!({"base": "calico", "palette": {"fur": c}}));
        bad(json!({"base": "calico", "palette": {"shadeTop": c}}));
    }
    bad(json!({"base": "calico", "palette": {"fur": 5}}));
    bad(json!({"base": "calico", "palette": {"fur": null}}));
    bad(json!({"base": "calico", "palette": {"rim": null}}));
    bad(json!({"base": "calico", "palette": {"eye": "#ffffff"}}));
    bad(json!({"base": "calico", "palette": 3}));
    // a null on a field the coat does not need registers, and the coat shows none of it
    let key = coat_key_for_spec(&json!({"base": "calico", "palette": {"shadeTop": null}})).expect("null shadeTop registers");
    assert!(cat_engine::render::coat(&key).shade_top.is_none());
    assert!(cat_engine::render::coat("calico").shade_top.is_some());
}
