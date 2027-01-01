//! Coat data: read once from `assets/coats.json` (dumped from `COATS`, `www/engine/rig.js:36-284`; contract C3). Nothing
//! here is retyped from the JS; a missing key is `None` exactly where the JS reads `undefined`/`null`.

use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

/// An 8-bit RGBA colour, parsed from a CSS colour string the way a canvas does (`#rrggbb`, `#rgb`, `rgb[a](..)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Col {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Col {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Col {
        Col { r, g, b, a: 255 }
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Col {
        Col { r, g, b, a }
    }
    /// Parses a CSS colour; panics on a form the drawing does not use (the data is ours, so that is a bug, never a fallback).
    pub fn parse(s: &str) -> Col {
        let s = s.trim();
        if let Some(h) = s.strip_prefix('#') {
            let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or_else(|_| panic!("bad colour {s}"));
            return match h.len() {
                6 => Col::rgb(p(0), p(2), p(4)),
                3 => {
                    let q = |i: usize| u8::from_str_radix(&h[i..i + 1], 16).unwrap_or_else(|_| panic!("bad colour {s}")) * 17;
                    Col::rgb(q(0), q(1), q(2))
                }
                _ => panic!("bad colour {s}"),
            };
        }
        let inner = s.strip_prefix("rgba(").or_else(|| s.strip_prefix("rgb(")).and_then(|t| t.strip_suffix(')')).unwrap_or_else(|| panic!("bad colour {s}"));
        let n: Vec<f64> = inner.split(',').map(|t| t.trim().parse::<f64>().unwrap_or_else(|_| panic!("bad colour {s}"))).collect();
        let a = if n.len() > 3 { (n[3] * 255.0).round().clamp(0.0, 255.0) as u8 } else { 255 };
        Col::rgba(n[0].round().clamp(0.0, 255.0) as u8, n[1].round().clamp(0.0, 255.0) as u8, n[2].round().clamp(0.0, 255.0) as u8, a)
    }
    /// The same colour with its alpha scaled by `k` (a canvas `globalAlpha`).
    pub fn scaled(self, k: f64) -> Col {
        Col { a: (self.a as f64 * k.clamp(0.0, 1.0)).round() as u8, ..self }
    }
    /// Straight RGBA bytes; each canvas backend turns them into its own colour type.
    pub fn bytes(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

#[derive(Clone, Debug)]
pub struct Morph {
    pub skull: Option<[f64; 3]>,
    pub body_fat: f64,
    pub ear_style: String,
    pub ear_len: f64,
    pub tail_style: String,
    pub tail_len: f64,
    pub ruff: bool,
}

#[derive(Clone, Debug)]
pub struct Coat {
    pub fur: Col,
    pub rim: Col,
    pub eye: Col,
    pub lid: Col,
    pub mouth: Col,
    pub pupil: Option<Col>,
    pub spin: [[f64; 3]; 2],
    pub stripe: Option<Col>,
    pub styled: bool,
    pub morph: Option<Morph>,
    pub shade_top: Option<Col>,
    pub shade_bot: Option<Col>,
    pub pattern: Option<String>,
    pub accent: Option<Col>,
    pub inner_ear: Option<Col>,
    pub nose: Option<Col>,
    pub blush: Option<Col>,
    pub mouth_line: Option<Col>,
    pub whiskers: Option<Col>,
    pub collar: Option<Col>,
    pub bell: Option<Col>,
    pub shrine_mark: Option<Col>,
    pub moon: Option<Col>,
    pub iris: Option<Col>,
    pub iris_hi: Option<Col>,
    pub patch_a: Option<Col>,
    pub patch_b: Option<Col>,
    pub point_col: Option<Col>,
    pub point_soft: Option<Col>,
    pub belly_col: Option<Col>,
    pub bib_col: Option<Col>,
}

impl Coat {
    fn from_json(name: &str, j: &Value) -> Coat {
        let opt = |k: &str| j.get(k).and_then(Value::as_str).map(Col::parse);
        let req = |k: &str| opt(k).unwrap_or_else(|| panic!("coat {name}: missing colour {k}"));
        let spin = j.get("spin").and_then(Value::as_array).map(|a| {
            let c = |i: usize| -> [f64; 3] {
                let t = a[i].as_array().expect("spin colour");
                [t[0].as_f64().unwrap(), t[1].as_f64().unwrap(), t[2].as_f64().unwrap()]
            };
            [c(0), c(1)]
        });
        let morph = j.get("morph").and_then(Value::as_object).map(|m| {
            let f = |k: &str, d: f64| m.get(k).and_then(Value::as_f64).unwrap_or(d);
            let s = |k: &str, d: &str| m.get(k).and_then(Value::as_str).unwrap_or(d).to_string();
            Morph {
                skull: m.get("skull").and_then(Value::as_array).map(|a| [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]),
                body_fat: f("bodyFat", 1.0),
                ear_style: s("earStyle", "normal"),
                ear_len: f("earLen", 1.0),
                tail_style: s("tailStyle", "normal"),
                tail_len: f("tailLen", 1.0),
                ruff: m.get("ruff").and_then(Value::as_bool).unwrap_or(false),
            }
        });
        Coat {
            fur: req("fur"),
            rim: req("rim"),
            eye: req("eye"),
            lid: req("lid"),
            mouth: req("mouth"),
            pupil: opt("pupil"),
            spin: spin.unwrap_or_else(|| panic!("coat {name}: missing spin")),
            stripe: opt("stripe"),
            styled: j.get("styled").and_then(Value::as_bool).unwrap_or(false),
            morph,
            shade_top: opt("shadeTop"),
            shade_bot: opt("shadeBot"),
            pattern: j.get("pattern").and_then(Value::as_str).map(str::to_string),
            accent: opt("accent"),
            inner_ear: opt("innerEar"),
            nose: opt("nose"),
            blush: opt("blush"),
            mouth_line: opt("mouthLine"),
            whiskers: opt("whiskers"),
            collar: opt("collar"),
            bell: opt("bell"),
            shrine_mark: opt("shrineMark"),
            moon: opt("moon"),
            iris: opt("iris"),
            iris_hi: opt("irisHi"),
            patch_a: opt("patchA"),
            patch_b: opt("patchB"),
            point_col: opt("pointCol"),
            point_soft: opt("pointSoft"),
            belly_col: opt("bellyCol"),
            bib_col: opt("bibCol"),
        }
    }
    pub fn ruff(&self) -> bool {
        self.morph.as_ref().is_some_and(|m| m.ruff)
    }
    pub fn pattern_is(&self, p: &str) -> bool {
        self.pattern.as_deref() == Some(p)
    }
}

const COATS_JSON: &str = include_str!("../../assets/coats.json");
const DEFAULT_COAT: &str = "kitsune";

fn table() -> &'static HashMap<String, Coat> {
    static T: OnceLock<HashMap<String, Coat>> = OnceLock::new();
    T.get_or_init(|| {
        let v: Value = serde_json::from_str(COATS_JSON).expect("assets/coats.json is not JSON");
        let coats = v.get("coats").and_then(Value::as_object).expect("assets/coats.json has no \"coats\"");
        coats.iter().map(|(k, c)| (k.clone(), Coat::from_json(k, c))).collect()
    })
}

/// The coat called `name`. An unknown name draws the default coat like the JS (`COATS[o.coat] || COATS[coatName]`), and
/// says so once on stderr: it is a config error, not something to hide.
pub fn coat(name: &str) -> &'static Coat {
    let t = table();
    t.get(name).unwrap_or_else(|| {
        static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            eprintln!("cat-engine: unknown coat {name:?}, drawing {DEFAULT_COAT}");
        }
        &t[DEFAULT_COAT]
    })
}

/// Registers a Story coat spec and returns its `spec:<hex>` key (phase 4).
pub fn register_spec(_spec: &Value) -> Result<String, String> {
    Err("not yet".to_string())
}

pub fn coat_names() -> Vec<String> {
    table().keys().cloned().collect()
}
