//! Protocol codec (contract C2): encodes the main -> helper Story commands and decodes the helper -> main lines.
//! `story_wire.rs` (phase 6) only calls these. Lines are exactly the shapes of `story-protocol.jsonl`.

use crate::{CoatSpec, Pickup, PickupOutcome, Currency, Story, StoryCat, StoryEvent};
use serde_json::{json, Map, Value};

/// Numbers on the wire keep 4 decimals, so `0.55 x 0.85` is `0.4675` and an `f32` `0.6` is `0.6`.
fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn spec_value(spec: &CoatSpec) -> Value {
    serde_json::to_value(spec).expect("a CoatSpec always serializes")
}

/// The mode the engine gets: forced or manual sleep is `sleep`, else the user's mode.
fn wire_mode(cat: &StoryCat) -> &str {
    if cat.effective_sleep() {
        "sleep"
    } else {
        &cat.user_mode
    }
}

/// The Story fields of the `config` object (`story`, `mode`, `speed`, `coatSpec`, `extraCats`), for the caller to merge
/// into its config or send on their own. `settings_scale` is `settings.scale`; extra cats get `factor x settings_scale`.
pub fn config_fields(story: &Story, settings_scale: f64, now_unix_ms: i64) -> Map<String, Value> {
    let mut cfg = Map::new();
    cfg.insert("story".into(), json!(true));
    if let Some(main) = story.cats.first() {
        cfg.insert("mode".into(), json!(wire_mode(main)));
        cfg.insert("speed".into(), json!(main.speed()));
        cfg.insert("coatSpec".into(), spec_value(&main.spec));
    }
    let extras: Vec<Value> = story
        .cats
        .iter()
        .skip(1)
        .map(|c| {
            json!({
                "coat": c.spec.base,
                "mode": wire_mode(c),
                "scale": round4(c.scale_factor(now_unix_ms) * settings_scale),
                "spec": spec_value(&c.spec),
                "speed": c.speed(),
            })
        })
        .collect();
    cfg.insert("extraCats".into(), Value::Array(extras));
    cfg
}

/// `c {"silent":true,"config":{...Story fields...}}`
pub fn config_line(story: &Story, settings_scale: f64, now_unix_ms: i64) -> String {
    format!("c {}", json!({ "silent": true, "config": config_fields(story, settings_scale, now_unix_ms) }))
}

fn action_line(action: &str, payload: Value) -> String {
    format!("a {}", json!({ "action": action, "payload": payload }))
}

/// `a {"action":"storyItem",...}`: `x` is 0..1 of the surface width.
pub fn spawn_line(pickup: &Pickup, x: f32) -> String {
    let kind = match pickup.kind {
        Currency::Cash => "cash",
        Currency::Gem => "gem",
    };
    action_line("storyItem", json!({ "id": pickup.id, "kind": kind, "x": round4(f64::from(x)), "catcher": pickup.catcher }))
}

/// `a {"action":"storyClear","payload":null}`
pub fn clear_line() -> String {
    action_line("storyClear", Value::Null)
}

/// `a {"action":"toast","payload":{"text":...}}`
pub fn toast_line(text: &str) -> String {
    action_line("toast", json!({ "text": text }))
}

const ACT_KINDS: [&str; 8] = ["greet", "play", "chase", "pounce", "steal", "nap", "drag", "poke"];

/// The `caps` of a `ready` line, `None` when the line is not a `ready` or has none.
pub fn ready_caps(line: &str) -> Option<Vec<String>> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v.get("t")?.as_str()? != "ready" {
        return None;
    }
    v.get("caps")?.as_array().map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_string)).collect())
}

/// Decodes one helper stdout line. `Ok(None)` = a line that is not a Story event (`ready`, `yarn`, `log`, ...);
/// `Err` = a `pickup` or `act` line that is malformed.
pub fn decode(line: &str) -> Result<Option<StoryEvent>, String> {
    let v: Value = serde_json::from_str(line).map_err(|e| format!("not JSON: {e}"))?;
    match v.get("t").and_then(Value::as_str) {
        Some("pickup") => decode_pickup(&v).map(Some),
        Some("act") => decode_act(&v).map(Some),
        _ => Ok(None),
    }
}

fn decode_pickup(v: &Value) -> Result<StoryEvent, String> {
    let id = v.get("id").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).ok_or("pickup: missing id")?;
    let outcome = match v.get("ev").and_then(Value::as_str) {
        Some("expired") => PickupOutcome::Expired,
        Some("caught") => match v.get("by") {
            Some(Value::String(s)) if s == "user" => PickupOutcome::CaughtByUser,
            Some(n) if n.is_u64() => PickupOutcome::CaughtByCat(n.as_u64().unwrap_or(0) as usize),
            _ => return Err("pickup: caught needs by = \"user\" or a cat index".into()),
        },
        other => return Err(format!("pickup: unknown ev {other:?}")),
    };
    Ok(StoryEvent::Pickup { id, outcome })
}

fn decode_act(v: &Value) -> Result<StoryEvent, String> {
    let kind = v.get("kind").and_then(Value::as_str).ok_or("act: missing kind")?;
    if !ACT_KINDS.contains(&kind) {
        return Err(format!("act: unknown kind '{kind}'"));
    }
    let cats = v
        .get("cats")
        .and_then(Value::as_array)
        .ok_or("act: missing cats")?
        .iter()
        .map(|c| c.as_u64().map(|n| n as usize).ok_or_else(|| "act: cat index is not a number".to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(StoryEvent::Act { kind: kind.to_string(), cats })
}
