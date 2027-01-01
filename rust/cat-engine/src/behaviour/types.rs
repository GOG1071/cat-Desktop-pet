//! State shared by the World's logic files: settings, one pet, and its roam / fetch / demo bookkeeping.

use super::controller::{Controller, FrameCat};
use super::yarn::Yarn;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Follow,
    Roam,
    Sleep,
}

/// `cfg` of `pet-app.js:32-51` (the JS literals are the defaults until the host's config arrives).
#[derive(Debug, Clone)]
pub struct Cfg {
    pub coat: String,
    pub scale: f64,
    pub sound: bool,
    pub sound_volume: f64,
    pub yarn_enabled: bool,
    pub mode: Mode,
    pub react_clicks: bool,
    pub react_scroll: bool,
    pub react_shake: bool,
    pub click_ripples: bool,
    pub show_outline: bool,
    pub show_shadow: bool,
    pub show_bones: bool,
    pub max_fps: f64,
    pub visible: bool,
    pub cursor_offset: f64,
    /// Story-mode state (contract C2); inert while `story.on` is false.
    pub story: super::story::StoryState,
}

impl Default for Cfg {
    fn default() -> Cfg {
        Cfg {
            coat: "kitsune".into(),
            scale: 1.0,
            sound: true,
            sound_volume: 0.75,
            yarn_enabled: true,
            mode: Mode::Follow,
            react_clicks: true,
            react_scroll: true,
            react_shake: true,
            click_ripples: false,
            show_outline: true,
            show_shadow: true,
            show_bones: false,
            max_fps: 30.0,
            visible: true,
            cursor_offset: 22.0,
            story: Default::default(),
        }
    }
}

/// `heldYarn`: `{ t, isDemo, freeCarry, fetching, t0, x0, y0 }`.
#[derive(Debug, Clone, Copy)]
pub struct Held {
    pub t: f64,
    pub is_demo: bool,
    pub free_carry: bool,
    pub fetching: bool,
    pub t0: Option<f64>,
    pub x0: f64,
    pub y0: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Demo {
    pub t: f64,
    pub wait: f64,
    pub x: f64,
    pub y: f64,
    pub dir: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    Grab,
    Swat,
    None,
}

#[derive(Debug, Clone, Copy)]
pub struct Fetch {
    pub cur: (f64, f64),
    pub speed: f64,
    pub then: Then,
    /// Story: a point to run to instead of the pet's own yarn (a pickup's landing spot).
    pub target: Option<(f64, f64)>,
}

#[derive(Debug, Clone, Copy)]
pub struct Goal {
    pub x: f64,
    pub y: f64,
    pub speed: f64,
    pub pace_at: f64,
}

#[derive(Debug, Clone)]
pub struct Roam {
    pub next_at: f64,
    pub target_x: f64,
    pub target_y: f64,
    pub chasing_yarn: bool,
    /// Owner (pet id) of the ball being chased: usually its own, sometimes another cat's.
    pub chase: Option<u32>,
    pub goal: Option<Goal>,
    pub cur: Option<(f64, f64)>,
    pub napping: bool,
}

/// Social: a glided walking target (`p.drive`).
#[derive(Debug, Clone, Copy)]
pub struct Drive {
    pub cur: (f64, f64),
    pub goal: (f64, f64),
    pub speed: f64,
}

pub struct Pet {
    pub id: u32,
    pub coat: String,
    /// Extra cats only; the main cat uses `cfg.mode`.
    pub mode: Mode,
    pub scale: f64,
    pub cat: Controller,
    pub yarn: Yarn,
    pub state: &'static str,
    pub frame_cat: Option<FrameCat>,
    pub last_cat_pos: Option<(f64, f64)>,
    pub vel: (f64, f64),
    pub held_yarn: Option<Held>,
    pub yarn_under: bool,
    pub demo: Option<Demo>,
    pub fetch: Option<Fetch>,
    pub follow_dest: Option<(f64, f64)>,
    pub follow_cur: Option<(f64, f64)>,
    pub follow_trot: bool,
    pub load_left: f64,
    pub spawn_pending: bool,
    pub roam: Roam,
    pub drive: Option<Drive>,
    pub social_at: f64,
    pub sep_at: f64,
    /// Story movement multiplier (1.0 normal, 0.6 starving or thirsty); always 1.0 outside Story.
    pub speed: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Ripple {
    pub x: f64,
    pub y: f64,
    pub t: f64,
    pub s: f64,
}

/// `pointer` of `pet-app.js:543`.
#[derive(Debug, Clone, Copy)]
pub struct Pointer {
    pub x: f64,
    pub y: f64,
    pub seen: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct LeftDrag {
    pub x0: f64,
    pub y0: f64,
    pub active: bool,
}

/// `screenMap`: this overlay's monitor in physical desktop px.
#[derive(Debug, Clone, Copy)]
pub struct ScreenMap {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// JS `Math.round`: halves go up.
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}
