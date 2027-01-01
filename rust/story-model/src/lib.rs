//! Story mode rules (plans/story-mode, contract C3). Phase 1 leaves the types and the public signatures; phase 2
//! fills the bodies and adds `balance`, `model`, `save`, `coatmix`, `proto` and `tests` modules without changing a type.
//! Pure and seeded: no clock reads (callers pass `now_unix_ms`), no GUI dependency.

#![allow(dead_code, unused_variables)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// mulberry32, shared as source with the engine (decision D3): no `cat-engine` dependency.
#[path = "../../cat-engine/src/behaviour/rng.rs"]
mod rng;

/// `story-parts.json`: the offered types, colours and the 7 colour field names (contract C4).
pub const PARTS_JSON: &str = include_str!("../../cat-engine/assets/story-parts.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sex {
    Male,
    Female,
}

/// `{"base":"<coat key>","palette":{"<field>":"<css colour>"|null}}`, as in contract C2.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoatSpec {
    pub base: String,
    pub palette: BTreeMap<String, Option<String>>,
}

/// Each need runs 0..=100.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Needs {
    pub food: f32,
    pub water: f32,
    pub sleep: f32,
    pub happiness: f32,
}

/// Kept for the panel label: one named colour, or the blend of two.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ColourRef {
    Named(String),
    Blend(String, String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoryCat {
    pub sex: Sex,
    pub type_id: String,
    pub colour: ColourRef,
    pub spec: CoatSpec,
    pub needs: Needs,
    pub asleep: bool,
    pub user_mode: String,
    pub born_unix_ms: i64,
    pub starter: bool,
    pub last_interaction_ms: i64,
    pub wake_grace_until_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Currency {
    Cash,
    Gem,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pickup {
    pub id: u32,
    pub kind: Currency,
    pub value: u32,
    pub catcher: Option<usize>,
    pub spawned_ms: i64,
}

/// The whole Story state. `live` is session-only and never saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Story {
    pub version: u32,
    pub cats: Vec<StoryCat>,
    pub cash: u64,
    pub gems: u64,
    pub pity: u32,
    pub rng_state: u32,
    pub saved_unix_ms: i64,
    pub next_pickup_ms: i64,
    pub next_breed_check_ms: i64,
    pub next_pickup_id: u32,
    #[serde(skip)]
    pub live: Vec<Pickup>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PickupOutcome {
    CaughtByUser,
    CaughtByCat(usize),
    Expired,
}

/// Decoded helper lines (contract C2).
#[derive(Debug, Clone, PartialEq)]
pub enum StoryEvent {
    Pickup { id: u32, outcome: PickupOutcome },
    Act { kind: String, cats: Vec<usize> },
}

/// What the caller must do after a model call.
#[derive(Debug, Clone, PartialEq)]
pub enum StoryOut {
    PushConfig,
    SpawnPickup(Pickup, f32),
    Clear,
    Toast(String),
    Save,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopItem {
    Food,
    Water,
    Treat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopTarget {
    Cat(usize),
    All,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ShopError {
    NotEnough,
    NoSuchCat,
}

/// One entry of the onboarding pick: sex, type id and colour id (ids from `parts()`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StarterPick {
    pub sex: Sex,
    pub type_id: String,
    pub colour_id: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PartType {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PartColour {
    pub id: String,
    pub label: String,
    pub palette: BTreeMap<String, Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Parts {
    pub version: u32,
    pub colour_fields: Vec<String>,
    pub types: Vec<PartType>,
    pub colours: Vec<PartColour>,
}

impl StoryCat {
    /// Asleep by the model or by the user's mode.
    pub fn effective_sleep(&self) -> bool {
        unimplemented!("phase 2")
    }
}

impl Story {
    /// 60 cash, 2 gems, pity 0, no cats until `onboard`.
    pub fn new(seed: u64, now_unix_ms: i64) -> Story {
        unimplemented!("phase 2")
    }
    pub fn parts() -> Parts {
        unimplemented!("phase 2")
    }
    /// Applies the offline catch-up (asleep rates, capped) for the time since `saved_unix_ms`.
    pub fn resume(&mut self, now_unix_ms: i64) -> Vec<StoryOut> {
        unimplemented!("phase 2")
    }
    pub fn step(&mut self, dt_s: f64, now_unix_ms: i64) -> Vec<StoryOut> {
        unimplemented!("phase 2")
    }
    pub fn on_event(&mut self, ev: &StoryEvent, now_unix_ms: i64) -> Vec<StoryOut> {
        unimplemented!("phase 2")
    }
    pub fn buy_and_feed(&mut self, target: ShopTarget, item: ShopItem) -> Result<Vec<StoryOut>, ShopError> {
        unimplemented!("phase 2")
    }
    pub fn onboard(&mut self, picks: &[StarterPick], now_unix_ms: i64) -> Result<Vec<StoryOut>, String> {
        unimplemented!("phase 2")
    }
    pub fn wake(&mut self, cat: usize, now_unix_ms: i64) -> Result<Vec<StoryOut>, String> {
        unimplemented!("phase 2")
    }
    pub fn set_user_mode(&mut self, cat: usize, mode: &str) -> Result<(), String> {
        unimplemented!("phase 2")
    }
    /// Drops every live pickup uncredited (mode switch, reset).
    pub fn clear(&mut self) -> Vec<StoryOut> {
        unimplemented!("phase 2")
    }
    /// The helper restarted: live pickups are lost uncredited.
    pub fn on_overlay_restart(&mut self) {
        unimplemented!("phase 2")
    }
}
