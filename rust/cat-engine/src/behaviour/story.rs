//! Story-mode behaviour (contract C2): pickups, catching, spec coats, `act` events. Everything here runs only while the
//! config said `"story": true`; with it off no function in this file changes any state, so Sandbox traces are untouched.

use super::types::{js_round, Then};
use crate::contract::{Item, PickupKind, PickupView, Rect};
use crate::world::World;
use serde_json::{json, Value};

/// Pickup radius in px at cat scale 1 (contract: 14 px x the global cat scale).
const PICKUP_R: f64 = 14.0;
const GRAVITY: f64 = 900.0;
const RESTITUTION: f64 = 0.3;
/// Seconds a landed pickup lies before it starts to fade, and the length of the fade.
const LIE_S: f64 = 10.0;
const FADE_S: f64 = 1.0;
/// Click hitbox margin beyond the radius (as the yarn's `r + 12`).
const HIT_PAD: f64 = 12.0;
/// A catcher's paw hotspot must come this close to the rim (`r + REACH`).
const REACH: f64 = 20.0;
/// Where a resting pickup sits above the bottom bound, per unit of cat scale (the yarn's ground line).
const GROUND_LIFT: f64 = 27.0;

#[derive(Debug, Clone)]
pub struct Pickup {
    pub id: u32,
    pub kind: PickupKind,
    pub x: f64,
    pub y: f64,
    pub vy: f64,
    pub r: f64,
    pub bounced: bool,
    /// Seconds since it came to rest; `None` while it falls.
    pub rest: Option<f64>,
    pub age: f64,
    pub catcher: Option<usize>,
}

/// The on-screen half of Story state; lives in `Cfg` because `World` is owned by phase 1.
#[derive(Debug, Clone, Default)]
pub struct StoryState {
    pub on: bool,
    pub items: Vec<Pickup>,
    /// The `pickups` array last sent in a `yarn` line.
    pub last_sent: Vec<[f64; 3]>,
}

impl Pickup {
    fn alpha(&self) -> f64 {
        match self.rest {
            Some(t) if t > LIE_S => (1.0 - (t - LIE_S) / FADE_S).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }
}

impl World {
    pub(crate) fn story_log(&mut self, msg: String) {
        if self.cfg.story.on {
            self.story_out.push(json!({ "t": "log", "msg": msg }));
        }
    }

    /// `act` line for the host: `cats` are pet indexes.
    pub(crate) fn story_act(&mut self, kind: &str, cats: &[usize]) {
        if !self.cfg.story.on {
            return;
        }
        self.story_out.push(json!({ "t": "act", "kind": kind, "cats": cats }));
    }

    /// Turning Story off: no pickups, no leftover speed.
    pub(crate) fn story_off(&mut self) {
        self.cfg.story.items.clear();
        self.cfg.story.on = false;
        for p in self.pets.iter_mut() {
            p.speed = 1.0;
            if p.fetch.is_some_and(|f| f.target.is_some()) {
                p.fetch = None;
            }
        }
        self.sync_yarn_hitbox(true);
    }

    /// Registered coat key for a spec, or the base key with a log line when it is refused.
    /// Returns `(key, warning)`.
    pub(crate) fn story_coat(&self, base: &str, spec: Option<&Value>) -> (String, Option<String>) {
        let mut warn = None;
        if let Some(s) = spec {
            match crate::coat_key_for_spec(s) {
                Ok(k) => return (k, None),
                Err(e) => warn = Some(format!("story coat spec refused ({e}), drawing {base}")),
            }
        }
        if crate::world::coat_known(base) {
            (base.to_string(), warn)
        } else {
            let d = super::types::Cfg::default().coat;
            (d.clone(), Some(format!("story coat {base:?} unknown, drawing {d}")))
        }
    }

    fn pickup_ground(&self) -> f64 {
        self.h - 48.0 - GROUND_LIFT * self.cfg.scale
    }

    /// `storyItem`: one pickup at the top edge. A live id is ignored.
    pub(crate) fn story_item(&mut self, payload: &Value) {
        if !self.cfg.story.on {
            return;
        }
        let Some(id) = payload.get("id").and_then(|v| v.as_u64()).and_then(|v| u32::try_from(v).ok()) else {
            self.story_log("storyItem without a valid id".into());
            return;
        };
        let kind = match payload.get("kind").and_then(|v| v.as_str()) {
            Some("cash") => PickupKind::Cash,
            Some("gem") => PickupKind::Gem,
            other => {
                self.story_log(format!("storyItem {id}: unknown kind {other:?}"));
                return;
            }
        };
        if self.cfg.story.items.iter().any(|p| p.id == id) {
            return;
        }
        let fx = payload.get("x").and_then(|v| v.as_f64()).unwrap_or(0.5).clamp(0.0, 1.0);
        let catcher = payload.get("catcher").and_then(|v| v.as_u64()).map(|c| c as usize);
        let r = PICKUP_R * self.cfg.scale;
        self.cfg.story.items.push(Pickup { id, kind, x: fx * self.w, y: 0.0, vy: 0.0, r, bounced: false, rest: None, age: 0.0, catcher });
        self.sync_yarn_hitbox(false);
    }

    /// `storyClear`: drop everything, no events.
    pub(crate) fn story_clear(&mut self) {
        self.cfg.story.items.clear();
        for p in self.pets.iter_mut() {
            if p.fetch.is_some_and(|f| f.target.is_some()) {
                p.fetch = None;
            }
        }
        self.sync_yarn_hitbox(true);
    }

    /// Click at (x, y): takes the nearest pickup under it for the user. True when one was taken.
    pub(crate) fn story_click(&mut self, x: f64, y: f64) -> bool {
        if !self.cfg.story.on {
            return false;
        }
        let hit = self
            .cfg
            .story
            .items
            .iter()
            .enumerate()
            .map(|(i, p)| (i, (p.x - x).hypot(p.y - y), p.r))
            .filter(|(_, d, r)| *d <= r + HIT_PAD)
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let Some((i, _, _)) = hit else { return false };
        let p = self.cfg.story.items.remove(i);
        self.story_out.push(json!({ "t": "pickup", "id": p.id, "ev": "caught", "by": "user" }));
        let nearest = (0..self.pets.len())
            .filter_map(|q| self.pets[q].frame_cat.as_ref().map(|c| (q, (c.x - p.x).hypot(c.y - p.y))))
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        if let Some((q, _)) = nearest {
            self.cat_meow(q, 1.0);
        }
        self.sync_yarn_hitbox(false);
        true
    }

    /// The `[x, y, r]` circles for the `yarn` line, and whether they moved since the last one sent.
    pub(crate) fn story_pickup_boxes(&self) -> Vec<[f64; 3]> {
        self.cfg.story.items.iter().map(|p| [js_round(p.x), js_round(p.y), js_round(p.r + HIT_PAD)]).collect()
    }

    fn grabbed(&self, ci: usize) -> bool {
        (ci == 0 && self.left_drag.is_some_and(|d| d.active)) || self.user_holder() == Some(ci)
    }

    /// One step of the pickups and of the cats going for them (called once per `World::step`, before the cats move).
    pub(crate) fn story_tick(&mut self, dt: f64) {
        if !self.cfg.story.on {
            return;
        }
        let ground = self.pickup_ground();
        let mut items = std::mem::take(&mut self.cfg.story.items);
        let mut out: Vec<Value> = Vec::new();
        items.retain_mut(|p| {
            p.age += dt;
            match p.rest.as_mut() {
                Some(t) => {
                    *t += dt;
                    if *t >= LIE_S + FADE_S {
                        out.push(json!({ "t": "pickup", "id": p.id, "ev": "expired" }));
                        return false;
                    }
                }
                None => {
                    p.vy += GRAVITY * dt;
                    p.y += p.vy * dt;
                    if p.y >= ground {
                        p.y = ground;
                        if p.bounced {
                            p.vy = 0.0;
                            p.rest = Some(0.0);
                        } else {
                            p.bounced = true;
                            p.vy = -p.vy * RESTITUTION;
                        }
                    }
                }
            }
            true
        });
        self.cfg.story.items = items;
        self.story_out.extend(out);
        self.story_catchers();
    }

    /// Sends each catcher to its pickup and catches it on reach.
    fn story_catchers(&mut self) {
        let mut caught: Vec<(usize, usize)> = Vec::new(); // (item index, cat)
        let n = self.cfg.story.items.len();
        let mut busy = vec![false; self.pets.len()];
        for k in 0..n {
            let Some(ci) = self.cfg.story.items[k].catcher else { continue };
            if ci >= self.pets.len() || self.asleep(ci) || self.grabbed(ci) {
                self.cfg.story.items[k].catcher = None; // gives up; the pickup stays for the user
                continue;
            }
            let (px, py, r) = {
                let p = &self.cfg.story.items[k];
                (p.x, p.y, p.r)
            };
            let reach = self.pets[ci].frame_cat.as_ref().is_some_and(|c| (c.hotspot.0 - px).hypot(c.hotspot.1 - py) < r + REACH);
            if reach {
                caught.push((k, ci));
                continue;
            }
            if busy[ci] {
                continue;
            }
            busy[ci] = true;
            if self.pets[ci].fetch.is_none() {
                self.start_fetch(ci, Then::None);
                if let Some(f) = self.pets[ci].fetch.as_mut() {
                    f.target = Some((px, py));
                }
            } else if let Some(f) = self.pets[ci].fetch.as_mut().filter(|f| f.target.is_some()) {
                f.target = Some((px, py)); // a yarn fetch (no target) is left to finish first
            }
        }
        // a fetch towards a pickup nobody is after any more ends
        for ci in 0..self.pets.len() {
            if self.pets[ci].fetch.is_some_and(|f| f.target.is_some()) && !busy[ci] && !caught.iter().any(|c| c.1 == ci) {
                self.pets[ci].fetch = None;
            }
        }
        // remove in reverse so indexes stay valid
        caught.sort_by(|a, b| b.0.cmp(&a.0));
        for (k, ci) in caught {
            let p = self.cfg.story.items.remove(k);
            self.story_out.push(json!({ "t": "pickup", "id": p.id, "ev": "caught", "by": ci }));
            self.cat_trigger(ci, "pawBoth", None);
        }
    }
}

/// Pushes the Story items (pickups) of this frame as `(sort key, item)`, and their boxes as damage.
pub(crate) fn frame_items(w: &mut World, items: &mut Vec<(f64, Item)>, dirty: &mut Vec<Rect>) {
    if !w.cfg.story.on {
        return;
    }
    for p in &w.cfg.story.items {
        let spin = p.age * 4.0;
        items.push((p.y, Item::Pickup(PickupView { x: p.x, y: p.y, r: p.r, kind: p.kind, spin, alpha: p.alpha() })));
        let q = p.r * 1.5 + 4.0;
        dirty.push(Rect { x0: p.x - q, y0: p.y - q, x1: p.x + q, y1: p.y + q });
    }
}
