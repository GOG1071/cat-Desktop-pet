//! Story mode glue in the main process (plans/story-mode, phase 6): the clock, the save cadence, the capability gate,
//! the IPC with the overlay and the panel. No rules live here: every rule is in the `story-model` crate.
//!
//! Every config push to the overlay goes through `push_overlay_config`, so a panel or tray change can never overwrite
//! the Story cats with the Sandbox cats.

use crate::config::{Settings, CAT_WARN_ABOVE};
use crate::overlay::Overlay;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use story_model::balance::{ADULT_AGE_MS, FOOD_PRICE_CASH, TREAT_PRICE_GEMS, WATER_PRICE_CASH};
use story_model::{proto, save, ColourRef, Sex, ShopError, ShopItem, ShopTarget, StarterPick, Story, StoryEvent, StoryOut};

/// `trigger_digit` codes past the 1-9 hotkeys (the tray and panel add a cat or clear the extras).
pub const EXTRA_ADD: u8 = 100;
pub const EXTRA_CLEAR: u8 = 101;

/// Shown by the panel when Story is not offered (contract C5).
pub const UNAVAILABLE_REASON: &str = "Story mode needs the Native renderer. It comes to this platform in a later update.";
const PENDING_REASON: &str = "Waiting for the renderer to start.";
const STORY_CAP: &str = "story";
const STORY_DIGIT_TOAST: &str = "Use the panel in Story mode";
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// A wall gap longer than this is a suspended laptop: `resume` catches up, a step must not.
const MAX_WALL_GAP_S: f64 = 5.0;
/// `--story-speed` starts the onboarding with the pity counter here (the next attempt is the 10th).
const TEST_PITY: u32 = 9;

pub fn now_unix_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Seconds of model time for one tick: the wall gap (capped at 5 s) times `speed`.
pub fn tick_dt(last: Instant, now: Instant, speed: f64) -> f64 {
    now.saturating_duration_since(last).as_secs_f64().min(MAX_WALL_GAP_S) * speed
}

/// What the latest `ready` line says about the overlay (contract C5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// No `ready` yet: no step, no save.
    Pending,
    /// The overlay cannot draw Story (WebKit helper, GTK3, other platforms).
    Unavailable,
    Available,
}

/// What the caller does after a wire call. Saving is done inside the wire.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Push the overlay config (through `push_overlay_config`), with an optional toast.
    Config(Option<String>),
    /// One protocol line for the helper (`a {...}`).
    Line(String),
}

/// What the digit hotkeys do in Story mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigitGate {
    Run,
    Toast(&'static str),
    Ignore,
}

/// In Story the Story rules own the cat's coat, mode and cat list: 6 (coat) and 7 (mode) say so, add/clear do nothing.
pub fn digit_gate(digit: u8, story_on: bool) -> DigitGate {
    match (story_on, digit) {
        (true, 6 | 7) => DigitGate::Toast(STORY_DIGIT_TOAST),
        (true, EXTRA_ADD | EXTRA_CLEAR) => DigitGate::Ignore,
        _ => DigitGate::Run,
    }
}

/// Which tray items are enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayItems {
    pub change_coat: bool,
    pub add_cat: bool,
    pub remove_cats: bool,
}

pub fn tray_items(settings: &Settings, story_on: bool) -> TrayItems {
    TrayItems { change_coat: !story_on, add_cat: !story_on, remove_cats: !story_on && !settings.extra_cats.is_empty() }
}

pub struct StoryWire {
    data_dir: PathBuf,
    log_path: PathBuf,
    /// False under `--multi` and `--story-speed`: a test run never touches real progress.
    persist: bool,
    speed: f64,
    caps: Option<Vec<String>>,
    model: Option<Story>,
    /// A corrupt or newer save: the story is frozen (no step, no save) until Reset data.
    error: Option<String>,
    notice: Option<String>,
    last_tick: Option<Instant>,
    last_save: Option<Instant>,
    /// Model clock while `speed` is not 1 (a test aid): starts at the wall clock, advances by the scaled dt.
    virtual_ms: i64,
    /// Pickup circles of the last `yarn` message, in desktop px (for the input hook when yarn is off).
    pickup_boxes: Vec<(i32, i32, i32)>,
    pub tick_count: u64,
}

impl StoryWire {
    pub fn new(data_dir: PathBuf, log_path: PathBuf, persist: bool, speed: Option<f64>) -> StoryWire {
        StoryWire {
            data_dir,
            log_path,
            persist: persist && speed.is_none(),
            speed: speed.unwrap_or(1.0),
            caps: None,
            model: None,
            error: None,
            notice: None,
            last_tick: None,
            last_save: None,
            virtual_ms: now_unix_ms(),
            pickup_boxes: Vec::new(),
            tick_count: 0,
        }
    }

    fn log(&self, msg: &str) {
        crate::log_line(&self.log_path, &format!("[story] {msg}"));
    }

    // --- gate ---

    /// Replaces the stored caps: every `ready` line says what THIS overlay can do.
    pub fn set_caps(&mut self, caps: Vec<String>) {
        self.caps = Some(caps);
    }

    pub fn gate(&self) -> Gate {
        match &self.caps {
            None => Gate::Pending,
            Some(c) if c.iter().any(|x| x == STORY_CAP) => Gate::Available,
            Some(_) => Gate::Unavailable,
        }
    }

    /// Story is the mode and the overlay can draw it: the Story cats, tray and hotkey rules apply.
    pub fn mode_on(&self, settings: &Settings) -> bool {
        settings.game_mode == "story" && self.gate() == Gate::Available
    }

    /// The story steps and saves: Story mode, a loaded model, no save error.
    pub fn running(&self, settings: &Settings) -> bool {
        self.mode_on(settings) && self.model.is_some() && self.error.is_none()
    }

    fn onboarded(&self) -> bool {
        self.model.as_ref().is_some_and(|s| !s.cats.is_empty())
    }

    // --- clock and persistence ---

    fn model_now(&self, wall_ms: i64) -> i64 {
        if self.speed == 1.0 { wall_ms } else { self.virtual_ms }
    }

    fn fresh_story(&self, wall_ms: i64) -> Story {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        let mut story = Story::new(seed, wall_ms);
        if self.speed != 1.0 {
            story.pity = TEST_PITY;
        }
        story
    }

    /// Loads the save when Story is the mode and nothing is loaded yet. A load error freezes the story.
    pub fn ensure_loaded(&mut self, settings: &Settings, wall_ms: i64) {
        if !self.mode_on(settings) || self.model.is_some() || self.error.is_some() {
            return;
        }
        self.virtual_ms = wall_ms;
        if !self.persist {
            self.model = Some(self.fresh_story(wall_ms));
            return;
        }
        match save::load(&self.data_dir) {
            Ok(Some(mut story)) => {
                let _ = story.resume(wall_ms);
                self.model = Some(story);
            }
            Ok(None) => self.model = Some(self.fresh_story(wall_ms)),
            Err(e) => {
                self.log(&format!("load failed: {e}"));
                self.error = Some(e.to_string());
            }
        }
    }

    /// Writes `story.json`. Never while frozen, never before onboarding, never in a test run.
    pub fn save_now(&mut self, wall_ms: i64) {
        if !self.persist || self.error.is_some() || self.gate() != Gate::Available {
            return;
        }
        let now = self.model_now(wall_ms);
        let Some(story) = self.model.as_mut() else { return };
        if story.cats.is_empty() {
            return;
        }
        story.saved_unix_ms = now;
        if let Err(e) = save::save(&self.data_dir, story) {
            self.log(&format!("save failed: {e}"));
            self.notice = Some(format!("Could not save the story: {e}"));
        }
        self.last_save = Some(Instant::now());
    }

    pub fn on_overlay_restart(&mut self) {
        if let Some(s) = self.model.as_mut() {
            s.on_overlay_restart();
        }
        self.pickup_boxes.clear();
        self.caps = None;
        self.last_tick = None;
    }

    // --- model outputs ---

    fn absorb(&mut self, outs: Vec<StoryOut>, wall_ms: i64) -> Vec<Effect> {
        let mut fx: Vec<Effect> = Vec::new();
        let mut want_save = false;
        for out in outs {
            match out {
                StoryOut::PushConfig => {
                    if !fx.iter().any(|e| matches!(e, Effect::Config(_))) {
                        fx.push(Effect::Config(None));
                    }
                }
                StoryOut::SpawnPickup(p, x) => fx.push(Effect::Line(proto::spawn_line(&p, x))),
                StoryOut::Clear => {
                    self.pickup_boxes.clear();
                    fx.push(Effect::Line(proto::clear_line()));
                }
                StoryOut::Toast(t) => fx.push(Effect::Line(proto::toast_line(&t))),
                StoryOut::Save => want_save = true,
            }
        }
        if want_save {
            self.save_now(wall_ms);
        }
        fx
    }

    /// One 1 s tick: steps the model by the wall clock and acts on the result; saves every 60 s.
    pub fn tick(&mut self, settings: &Settings, now: Instant, wall_ms: i64) -> Vec<Effect> {
        self.tick_count += 1;
        self.ensure_loaded(settings, wall_ms);
        if !self.running(settings) {
            self.last_tick = None;
            return Vec::new();
        }
        let dt = tick_dt(self.last_tick.unwrap_or(now), now, self.speed);
        self.last_tick = Some(now);
        self.virtual_ms += (dt * 1000.0) as i64;
        let model_now = self.model_now(wall_ms);
        let outs = match self.model.as_mut() {
            Some(s) => s.step(dt, model_now),
            None => return Vec::new(),
        };
        let mut fx = self.absorb(outs, wall_ms);
        if self.last_save.map_or(true, |t| now.saturating_duration_since(t) >= SAVE_EVERY) {
            self.save_now(wall_ms);
            self.last_save = Some(now);
        }
        fx.dedup();
        fx
    }

    /// A decoded helper line (`pickup` or `act`).
    pub fn on_event(&mut self, settings: &Settings, ev: &StoryEvent, wall_ms: i64) -> Vec<Effect> {
        if !self.running(settings) {
            return Vec::new();
        }
        let now = self.model_now(wall_ms);
        let outs = match self.model.as_mut() {
            Some(s) => s.on_event(ev, now),
            None => return Vec::new(),
        };
        self.absorb(outs, wall_ms)
    }

    /// Call after `settings.apply_patch` with the mode before it. Leaving Story saves and clears the pickups; entering it
    /// loads the save. Returns only `Line` effects: the caller pushes the config itself.
    pub fn on_mode_switch(&mut self, was_on: bool, settings: &Settings, wall_ms: i64) -> Vec<Effect> {
        let now_on = self.mode_on(settings);
        if !was_on && now_on {
            self.ensure_loaded(settings, wall_ms);
            self.last_tick = None;
        }
        if was_on && !now_on {
            self.save_now(wall_ms);
            self.pickup_boxes.clear();
            if let Some(s) = self.model.as_mut() {
                let _ = s.clear();
            }
            return vec![Effect::Line(proto::clear_line())];
        }
        Vec::new()
    }
}

// --- panel operations ---

fn item_of(name: &str) -> Option<ShopItem> {
    match name {
        "food" => Some(ShopItem::Food),
        "water" => Some(ShopItem::Water),
        "treat" => Some(ShopItem::Treat),
        _ => None,
    }
}

fn sex_of(name: &str) -> Option<Sex> {
    match name {
        "male" => Some(Sex::Male),
        "female" => Some(Sex::Female),
        _ => None,
    }
}

fn picks_of(args: &Value) -> Result<Vec<StarterPick>, String> {
    let cats = args.get("cats").and_then(Value::as_array).ok_or("Pick two cats first")?;
    cats.iter()
        .map(|c| {
            let text = |k: &str| c.get(k).and_then(Value::as_str).map(str::to_string);
            let sex = text("sex").as_deref().and_then(sex_of).ok_or("Pick male or female for each cat")?;
            Ok(StarterPick {
                sex,
                type_id: text("type").ok_or("Pick a type for each cat")?,
                colour_id: text("colour").ok_or("Pick a colour for each cat")?,
            })
        })
        .collect()
}

impl StoryWire {
    /// One `{t:'story', op, args}` from the panel. A refused op sets `notice`; the caller pushes the panel state back.
    pub fn panel_op(&mut self, settings: &Settings, op: &str, args: &Value, wall_ms: i64) -> Vec<Effect> {
        self.ensure_loaded(settings, wall_ms);
        if !self.mode_on(settings) {
            return Vec::new();
        }
        self.notice = None;
        if op == "reset" {
            return self.reset(wall_ms);
        }
        if !self.running(settings) {
            return Vec::new();
        }
        let now = self.model_now(wall_ms);
        let cat_arg = |k: &str| args.get(k).and_then(Value::as_u64).map(|n| n as usize);
        let Some(story) = self.model.as_mut() else { return Vec::new() };
        let result: Result<Vec<StoryOut>, String> = match op {
            "onboard" => picks_of(args).and_then(|p| story.onboard(&p, now)),
            "buy" => {
                let target = match args.get("target") {
                    Some(Value::String(s)) if s == "all" => Some(ShopTarget::All),
                    Some(n) => n.as_u64().map(|n| ShopTarget::Cat(n as usize)),
                    None => None,
                };
                let item = args.get("item").and_then(Value::as_str).and_then(item_of);
                match (item, target) {
                    (Some(item), Some(target)) => story.buy_and_feed(target, item).map_err(|e| match (e, item) {
                        (ShopError::NotEnough, ShopItem::Treat) => "Not enough gems".to_string(),
                        (ShopError::NotEnough, _) => "Not enough cash".to_string(),
                        (ShopError::NoSuchCat, _) => "No such cat".to_string(),
                    }),
                    _ => Err("Unknown shop item".to_string()),
                }
            }
            "wake" => cat_arg("cat").ok_or_else(|| "Pick a cat".to_string()).and_then(|c| story.wake(c, now)),
            "mode" => {
                let mode = args.get("mode").and_then(Value::as_str).unwrap_or("");
                cat_arg("cat")
                    .ok_or_else(|| "Pick a cat".to_string())
                    .and_then(|c| story.set_user_mode(c, mode))
                    .map(|()| vec![StoryOut::PushConfig, StoryOut::Save])
            }
            other => Err(format!("Unknown story action '{other}'")),
        };
        match result {
            Ok(outs) => self.absorb(outs, wall_ms),
            Err(msg) => {
                self.notice = Some(msg);
                Vec::new()
            }
        }
    }

    /// Reset data: the panel already asked twice. A corrupt save is renamed, not deleted (C6).
    fn reset(&mut self, wall_ms: i64) -> Vec<Effect> {
        if self.persist {
            if let Err(e) = save::reset(&self.data_dir) {
                self.log(&format!("reset failed: {e}"));
                self.notice = Some(format!("Could not reset the story: {e}"));
                return Vec::new();
            }
        }
        self.error = None;
        self.virtual_ms = wall_ms;
        self.model = Some(self.fresh_story(wall_ms));
        self.pickup_boxes.clear();
        self.last_tick = None;
        vec![Effect::Line(proto::clear_line()), Effect::Config(None)]
    }
}

// --- config for the overlay ---

impl StoryWire {
    /// The config object for the overlay: the Sandbox `Settings` payload, with the Story fields laid over it while Story
    /// runs. Story cats replace `mode` and `extraCats`, so no panel or tray change can bring the Sandbox cats back.
    pub fn overlay_config(&self, settings: &Settings, toast: Option<&str>, wall_ms: i64) -> Value {
        let mut cfg = serde_json::to_value(settings).unwrap_or_else(|_| json!({}));
        let Some(obj) = cfg.as_object_mut() else { return cfg };
        if self.mode_on(settings) && self.error.is_none() {
            if let Some(story) = &self.model {
                obj.extend(proto::config_fields(story, settings.scale, self.model_now(wall_ms)));
            }
        }
        if let Some(t) = toast {
            obj.insert("toast".to_string(), Value::String(t.to_string()));
        }
        cfg
    }

    // --- pickups as clickable shapes ---

    /// `[x, y, r]` circles of a `yarn` message's `pickups` (overlay px), empty unless Story runs.
    pub fn pickups_from(&self, msg: &Value, settings: &Settings) -> Vec<(f64, f64, f64)> {
        if !self.running(settings) || !settings.visible {
            return Vec::new();
        }
        let num = |a: &Value, k: usize| a.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        msg.get("pickups")
            .and_then(Value::as_array)
            .map(|l| l.iter().map(|b| (num(b, 0), num(b, 1), num(b, 2))).filter(|b| b.2 > 0.0).collect())
            .unwrap_or_default()
    }

    pub fn set_pickup_boxes(&mut self, boxes: Vec<(i32, i32, i32)>) {
        self.pickup_boxes = boxes;
    }

    /// The pickup circles (desktop px) that stay clickable when yarn is off.
    pub fn pickup_boxes(&self) -> &[(i32, i32, i32)] {
        &self.pickup_boxes
    }
}

/// The one way to push a config to the overlay (ready handler, panel or tray change, monitor move, Story outputs).
pub fn push_overlay_config(overlay: &Overlay, settings: &Settings, wire: &StoryWire, toast: Option<&str>, silent: bool) {
    overlay.send_config(wire.overlay_config(settings, toast, now_unix_ms()), silent);
}

/// Runs what the wire asked for. Nothing is sent before the overlay said `ready`.
pub fn run_effects(effects: Vec<Effect>, overlay: &Overlay, settings: &Settings, wire: &StoryWire, pet_ready: bool) {
    if !pet_ready {
        return;
    }
    for e in effects {
        match e {
            Effect::Config(toast) => push_overlay_config(overlay, settings, wire, toast.as_deref(), true),
            Effect::Line(line) => overlay.send_line(&line),
        }
    }
}

// --- state for the panel ---

impl StoryWire {
    /// The `story` object of the panel state (shape: plans/story-mode/phase-5-panel-ui.md).
    pub fn panel_json(&self) -> Value {
        let (available, reason) = match self.gate() {
            Gate::Available => (true, Value::Null),
            Gate::Pending => (false, json!(PENDING_REASON)),
            Gate::Unavailable => (false, json!(UNAVAILABLE_REASON)),
        };
        let parts = Story::parts();
        let type_label = |id: &str| parts.types.iter().find(|t| t.id == id).map_or(id.to_string(), |t| t.label.clone());
        let colour_label = |id: &str| parts.colours.iter().find(|c| c.id == id).map_or(id.to_string(), |c| c.label.clone());
        let now = self.model_now(now_unix_ms());
        let cats: Vec<Value> = self
            .model
            .iter()
            .flat_map(|s| s.cats.iter())
            .enumerate()
            .map(|(i, c)| {
                let adult = c.is_adult(now);
                let colour = match &c.colour {
                    ColourRef::Named(n) => colour_label(n),
                    ColourRef::Blend(a, b) => format!("{} + {}", colour_label(a), colour_label(b)),
                };
                json!({
                    "label": format!("{} {}", if adult { "Cat" } else { "Kitten" }, i + 1),
                    "sex": if c.sex == Sex::Male { "male" } else { "female" },
                    "type": type_label(&c.type_id),
                    "colour": colour,
                    "kitten": !adult,
                    "grownPct": (c.age_ms(now) as f64 / ADULT_AGE_MS as f64 * 100.0).clamp(0.0, 100.0).round(),
                    "needs": { "food": c.needs.food, "water": c.needs.water, "sleep": c.needs.sleep, "happiness": c.needs.happiness },
                    "asleep": c.effective_sleep(),
                    "mode": c.user_mode,
                })
            })
            .collect();
        let colours: Vec<Value> = parts
            .colours
            .iter()
            .map(|c| json!({ "id": c.id, "label": c.label, "swatch": c.palette.get("fur").and_then(|v| v.clone()).unwrap_or_else(|| "#888888".to_string()) }))
            .collect();
        let types: Vec<Value> = parts.types.iter().map(|t| json!({ "id": t.id, "label": t.label })).collect();
        json!({
            "available": available,
            "reason": reason,
            "error": self.error,
            "onboarded": self.onboarded(),
            "cash": self.model.as_ref().map_or(0, |s| s.cash),
            "gems": self.model.as_ref().map_or(0, |s| s.gems),
            "prices": { "food": FOOD_PRICE_CASH, "water": WATER_PRICE_CASH, "treat": TREAT_PRICE_GEMS },
            "cats": cats,
            "types": types,
            "colours": colours,
            "notice": self.notice,
        })
    }

    /// `catWarnAbove` and `story`, merged into the panel state.
    pub fn add_panel_state(&self, st: &mut Value) {
        st["catWarnAbove"] = json!(CAT_WARN_ABOVE);
        st["story"] = self.panel_json();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use story_model::{Currency, Pickup};

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("catpet-story-wire-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn wire(name: &str, persist: bool) -> (StoryWire, PathBuf) {
        let d = dir(name);
        (StoryWire::new(d.clone(), d.join("log.txt"), persist, None), d)
    }

    fn story_settings() -> Settings {
        let mut s = Settings::default();
        s.game_mode = "story".to_string();
        s
    }

    fn onboard_args() -> Value {
        json!({ "cats": [
            { "type": "kitsune", "colour": "black", "sex": "male" },
            { "type": "mochi", "colour": "white", "sex": "female" },
        ]})
    }

    #[test]
    fn gate_needs_caps() {
        let (mut w, _) = wire("gate", false);
        let story = story_settings();
        assert_eq!(w.gate(), Gate::Pending);
        assert!(!w.mode_on(&story), "before the first ready Story is pending");
        w.set_caps(vec![]);
        assert_eq!(w.gate(), Gate::Unavailable);
        assert!(!w.mode_on(&story), "a ready line without caps keeps Story off");
        assert_eq!(w.panel_json()["available"], json!(false));
        assert_eq!(w.panel_json()["reason"], json!(UNAVAILABLE_REASON));
        w.set_caps(vec!["story".into()]);
        assert!(w.mode_on(&story));
        assert!(!w.mode_on(&Settings::default()), "Sandbox stays Sandbox with the cap present");
        // a restart that falls back to a helper without caps turns Story off again
        w.set_caps(vec![]);
        assert!(!w.mode_on(&story));
        // Story requested but unavailable: the Sandbox payload goes out, not a Story one
        let cfg = w.overlay_config(&story, None, 0);
        assert!(cfg.get("story").is_none() && cfg.get("coatSpec").is_none());
    }

    #[test]
    fn load_error_freezes() {
        let (mut w, d) = wire("corrupt", true);
        std::fs::write(d.join("story.json"), b"{ not json").unwrap();
        w.set_caps(vec!["story".into()]);
        let st = story_settings();
        w.ensure_loaded(&st, 1_000);
        let err = w.panel_json()["error"].as_str().map(str::to_string).expect("the load error is shown");
        assert!(err.contains("story.json"), "the error names the file: {err}");
        assert!(!w.running(&st));
        assert!(w.tick(&st, Instant::now(), 2_000).is_empty());
        w.save_now(3_000);
        assert_eq!(std::fs::read(d.join("story.json")).unwrap(), b"{ not json", "a corrupt save is never overwritten");
        // Reset data renames it and starts fresh
        let fx = w.panel_op(&st, "reset", &json!({}), 4_000);
        assert!(!fx.is_empty());
        assert!(w.panel_json()["error"].is_null());
        assert!(!d.join("story.json").exists());
        assert!(std::fs::read_dir(&d).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with("story.json.corrupt-")));
    }

    #[test]
    fn tick_dt_wall_clock() {
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        assert!((tick_dt(t0, at(1.0), 1.0) - 1.0).abs() < 1e-9);
        assert!((tick_dt(t0, at(0.4), 1.0) - 0.4).abs() < 1e-9);
        assert!((tick_dt(t0, at(30.0), 1.0) - 5.0).abs() < 1e-9);
        assert!((tick_dt(t0, at(1.0), 60.0) - 60.0).abs() < 1e-9);
    }

    #[test]
    fn panel_ops() {
        let (mut w, _) = wire("ops", false);
        w.set_caps(vec!["story".into()]);
        let mut st = story_settings();
        assert!(st.scale == 0.85);
        let now = 1_000_000_i64;
        w.ensure_loaded(&st, now);
        assert_eq!(w.panel_json()["onboarded"], json!(false));
        // a refused onboarding sets the notice and changes nothing
        assert!(w.panel_op(&st, "onboard", &json!({ "cats": [] }), now).is_empty());
        assert!(w.panel_json()["notice"].is_string());
        let fx = w.panel_op(&st, "onboard", &onboard_args(), now);
        assert!(fx.iter().any(|e| matches!(e, Effect::Config(_))));
        let p = w.panel_json();
        assert_eq!((p["onboarded"].clone(), p["cats"].as_array().unwrap().len()), (json!(true), 2));
        // buy: cash falls by the price, the notice is cleared; too little cash is refused with a notice
        let cash = p["cash"].as_u64().unwrap();
        w.panel_op(&st, "buy", &json!({ "item": "food", "target": 0 }), now);
        assert_eq!(w.panel_json()["cash"].as_u64().unwrap(), cash - FOOD_PRICE_CASH);
        w.model.as_mut().unwrap().cash = 0;
        w.panel_op(&st, "buy", &json!({ "item": "water", "target": "all" }), now);
        assert_eq!(w.panel_json()["notice"], json!("Not enough cash"));
        // mode: shows in the next pushed extraCats[0].mode
        w.panel_op(&st, "mode", &json!({ "cat": 1, "mode": "sleep" }), now);
        assert_eq!(w.overlay_config(&st, None, now)["extraCats"][0]["mode"], json!("sleep"));
        assert_eq!(w.panel_json()["cats"][1]["mode"], json!("sleep"));
        w.panel_op(&st, "wake", &json!({ "cat": 1 }), now);
        assert_eq!(w.overlay_config(&st, None, now)["extraCats"][0]["mode"], json!("roam"));
        // scale: a grown extra and a fresh kitten ride on settings.scale
        let mut kitten = w.model.as_ref().unwrap().cats[1].clone();
        kitten.born_unix_ms = now;
        w.model.as_mut().unwrap().cats.push(kitten);
        let extras = w.overlay_config(&st, None, now)["extraCats"].clone();
        assert_eq!((extras[0]["scale"].as_f64(), extras[1]["scale"].as_f64()), (Some(0.85), Some(0.4675)));
        st.apply_patch(&json!({ "scale": 0.5 }));
        let extras = w.overlay_config(&st, None, now)["extraCats"].clone();
        assert_eq!((extras[0]["scale"].as_f64(), extras[1]["scale"].as_f64()), (Some(0.5), Some(0.275)));
        // Story: an updateConfig for size or fps still pushes the Story cats; Sandbox pushes the settings cats
        st.apply_patch(&json!({ "maxFps": 30, "extraCats": [{ "coat": "mochi", "mode": "roam", "scale": 0.85 }] }));
        let cfg = w.overlay_config(&st, None, now);
        assert_eq!(cfg["story"], json!(true));
        assert_eq!(cfg["extraCats"].as_array().unwrap().len(), 2, "the Story cats, not the settings cats");
        let mut sandbox = st.clone();
        sandbox.game_mode = "sandbox".to_string();
        let cfg = w.overlay_config(&sandbox, None, now);
        assert!(cfg.get("story").is_none());
        assert_eq!(cfg["extraCats"][0]["coat"], json!("mochi"));
        // reset: onboarding shows again, pickups are cleared
        w.model.as_mut().unwrap().live.push(Pickup { id: 1, kind: Currency::Cash, value: 3, catcher: None, spawned_ms: now });
        let fx = w.panel_op(&st, "reset", &json!({}), now);
        assert!(fx.contains(&Effect::Line(proto::clear_line())));
        assert_eq!(w.panel_json()["onboarded"], json!(false));
        assert!(w.model.as_ref().unwrap().live.is_empty());
    }

    #[test]
    fn tray_items_by_mode() {
        let mut st = Settings::default();
        st.extra_cats = vec![config_extra()];
        assert_eq!(tray_items(&st, false), TrayItems { change_coat: true, add_cat: true, remove_cats: true });
        assert_eq!(tray_items(&st, true), TrayItems { change_coat: false, add_cat: false, remove_cats: false });
        // digits 6 and 7 (and add / clear) do not reach the settings in Story; the others are unchanged
        assert_eq!(digit_gate(6, true), DigitGate::Toast(STORY_DIGIT_TOAST));
        assert_eq!(digit_gate(7, true), DigitGate::Toast(STORY_DIGIT_TOAST));
        assert_eq!(digit_gate(EXTRA_ADD, true), DigitGate::Ignore);
        assert_eq!(digit_gate(EXTRA_CLEAR, true), DigitGate::Ignore);
        for d in [1, 2, 3, 4, 5, 8, 9] {
            assert_eq!(digit_gate(d, true), DigitGate::Run);
        }
        for d in [6, 7, EXTRA_ADD, EXTRA_CLEAR] {
            assert_eq!(digit_gate(d, false), DigitGate::Run);
        }
    }

    fn config_extra() -> crate::config::ExtraCat {
        serde_json::from_value(json!({ "coat": "mochi", "mode": "roam", "scale": 0.85 })).unwrap()
    }
}
