//! Colour blend for kittens (contract C4): per field, average each channel and alpha of the two parents.

use crate::CoatSpec;
use std::collections::BTreeMap;

/// `r, g, b` 0..=255 and alpha 0..=1.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rgba(f64, f64, f64, f64);

fn parse_channel(s: &str) -> Result<f64, String> {
    s.trim().parse::<f64>().map_err(|_| format!("bad colour channel '{s}'"))
}

fn parse_colour(css: &str) -> Result<Rgba, String> {
    let t = css.trim();
    if let Some(hex) = t.strip_prefix('#') {
        let expanded: String = match hex.len() {
            3 => hex.chars().flat_map(|c| [c, c]).collect(),
            6 => hex.to_string(),
            _ => return Err(format!("bad hex colour '{css}'")),
        };
        let byte = |i: usize| u8::from_str_radix(&expanded[i..i + 2], 16).map_err(|_| format!("bad hex colour '{css}'"));
        return Ok(Rgba(f64::from(byte(0)?), f64::from(byte(2)?), f64::from(byte(4)?), 1.0));
    }
    let inner = t
        .strip_prefix("rgba(")
        .or_else(|| t.strip_prefix("rgb("))
        .and_then(|r| r.strip_suffix(')'))
        .ok_or_else(|| format!("unsupported colour '{css}'"))?;
    let parts: Vec<&str> = inner.split(',').collect();
    match parts.len() {
        3 => Ok(Rgba(parse_channel(parts[0])?, parse_channel(parts[1])?, parse_channel(parts[2])?, 1.0)),
        4 => Ok(Rgba(parse_channel(parts[0])?, parse_channel(parts[1])?, parse_channel(parts[2])?, parse_channel(parts[3])?)),
        _ => Err(format!("bad rgba colour '{css}'")),
    }
}

fn format_colour(c: Rgba) -> String {
    let ch = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    let alpha = ((c.3.clamp(0.0, 1.0) * 1000.0).round() / 1000.0).to_string();
    format!("rgba({},{},{},{})", ch(c.0), ch(c.1), ch(c.2), alpha)
}

/// The midpoint of two CSS colours as `rgba(...)`.
pub fn blend_colour(a: &str, b: &str) -> Result<String, String> {
    let (x, y) = (parse_colour(a)?, parse_colour(b)?);
    Ok(format_colour(Rgba((x.0 + y.0) / 2.0, (x.1 + y.1) / 2.0, (x.2 + y.2) / 2.0, (x.3 + y.3) / 2.0)))
}

/// Blend two fur palettes. A field only one parent has (or either has as `null`) is `None` in the result; the base is
/// `a`'s (the caller overrides it with the kitten's type).
pub fn blend(a: &CoatSpec, b: &CoatSpec) -> Result<CoatSpec, String> {
    let mut palette = BTreeMap::new();
    for key in a.palette.keys().chain(b.palette.keys()) {
        let va = a.palette.get(key).and_then(|v| v.as_deref());
        let vb = b.palette.get(key).and_then(|v| v.as_deref());
        let mixed = match (va, vb) {
            (Some(x), Some(y)) => Some(blend_colour(x, y).map_err(|e| format!("field {key}: {e}"))?),
            _ => None,
        };
        palette.insert(key.clone(), mixed);
    }
    Ok(CoatSpec { base: a.base.clone(), palette })
}
