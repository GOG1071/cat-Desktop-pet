//! Types shared by the render, behaviour and host lanes (contract C2, plans/native-linux-renderer/contract.md).
//! Frozen at the end of phase 1: lanes replace function bodies, never these signatures. A change request goes to the
//! contract owner.
//!
//! Numbers: f64 everywhere in `behaviour/`, `world.rs` and this file (the JS is f64); f32 only inside `render/` at the
//! raster boundary. Field names follow `www/engine/pose.js` (serde camelCase), so a pose recorded from the JS reads
//! straight into `Pose`.

use serde::{Deserialize, Serialize};

/// Axis-aligned box in surface-local CSS px.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// Damage box of one cat at scale 1, relative to its ground point (x, y): `[x0, y0, x1, y1]` in CSS px. The box at scale
/// `s` is each value times `s`. Measured in phase 1 by `tools/golden/extents.mjs` (every clip, pose, fx and bubble, 22
/// coats, all view angles, the controller's own poses) plus 4 px, and never smaller than the JS `catBox`
/// (-130, -180, 130, 88). `tests/contract_test.rs` fails when this is smaller than `tests/golden/extents.json` says.
pub const CAT_BOX: [f64; 4] = [-130.0, -180.0, 130.0, 88.0];

/// `www/engine/pose.js` `rest()`: one cat pose. Angles in radians, positions in cat units (a standing cat is ~100 tall).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pose {
    pub root: Root,
    pub pelvis: Body,
    pub chest: Body,
    pub head: Head,
    pub ear_l: Ear,
    pub ear_r: Ear,
    #[serde(rename = "legFL")]
    pub leg_fl: Leg,
    #[serde(rename = "legFR")]
    pub leg_fr: Leg,
    #[serde(rename = "legBL")]
    pub leg_bl: Leg,
    #[serde(rename = "legBR")]
    pub leg_br: Leg,
    pub tail: Tail,
    pub eyes: Eyes,
    pub mouth: Mouth,
    pub spinner: Spinner,
    pub shadow: Shadow,
    pub fx: FxPose,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Root { pub x: f64, pub y: f64, pub z: f64, pub yaw: f64, pub pitch: f64, pub roll: f64, pub pivot_y: f64, pub squash: f64 }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Body { pub x: f64, pub y: f64, pub z: f64, pub roll: f64 }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Head { pub x: f64, pub y: f64, pub z: f64, pub yaw: f64, pub pitch: f64, pub roll: f64 }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ear { pub pitch: f64, pub splay: f64 }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Leg { pub x: f64, pub y: f64, pub z: f64, pub curl: f64 }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tail { pub lift: f64, pub side: f64, pub curl_up: f64, pub curl_side: f64, pub wave: f64, pub phase: f64, pub ground: f64 }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Eyes { pub open: f64, pub look_x: f64, pub look_y: f64, pub happy: f64, pub dizzy: f64, pub phase: f64 }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mouth { pub open: f64 }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spinner { pub alpha: f64, pub phase: f64 }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shadow { pub alpha: f64, pub scale: f64 }
/// `pose.fx`: effect strengths 0..1 (zzz, hearts, stars, impacts, purr, meow bubble, ...).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FxPose {
    pub zzz: f64, pub hearts: f64, pub stars: f64, pub impact_l: f64, pub impact_r: f64,
    pub purr: f64, pub meow: f64, pub loud: f64, pub boil: f64, pub phase: f64,
}

impl Pose {
    /// `pose.js rest()`: the neutral standing pose every clip starts from.
    pub fn rest() -> Pose {
        let deg = std::f64::consts::PI / 180.0;
        let leg = |x: f64, z: f64| Leg { x, y: 0.0, z, curl: 0.0 };
        Pose {
            root: Root { x: 0.0, y: 0.0, z: 0.0, yaw: 0.0, pitch: 0.0, roll: 0.0, pivot_y: 0.0, squash: 1.0 },
            pelvis: Body { x: 0.0, y: 25.0, z: -15.0, roll: 0.0 },
            chest: Body { x: 0.0, y: 27.0, z: 13.0, roll: 0.0 },
            head: Head { x: 0.0, y: 50.0, z: 22.0, yaw: 0.0, pitch: 0.0, roll: 0.0 },
            ear_l: Ear { pitch: 0.0, splay: 0.0 },
            ear_r: Ear { pitch: 0.0, splay: 0.0 },
            leg_fl: leg(10.0, 17.0),
            leg_fr: leg(-10.0, 17.0),
            leg_bl: leg(10.0, -17.0),
            leg_br: leg(-10.0, -17.0),
            tail: Tail { lift: 35.0 * deg, side: 0.0, curl_up: 40.0 * deg, curl_side: 0.0, wave: 0.0, phase: 0.0, ground: 1.0 },
            eyes: Eyes { open: 1.0, look_x: 0.0, look_y: 0.0, happy: 0.0, dizzy: 0.0, phase: 0.0 },
            mouth: Mouth { open: 0.0 },
            spinner: Spinner { alpha: 0.0, phase: 0.0 },
            shadow: Shadow { alpha: 1.0, scale: 1.0 },
            fx: FxPose { zzz: 0.0, hearts: 0.0, stars: 0.0, impact_l: 0.0, impact_r: 0.0, purr: 0.0, meow: 0.0, loud: 1.0, boil: 0.0, phase: 0.0 },
        }
    }
}

/// `opts.fx` of `CatRig.draw` (`rig.js:1701`): false only turns the effect layers off; strengths live in `Pose::fx`.
pub type Fx = bool;

/// opts of `draw(ctx, pose, opts)`, `rig.js:1701`, as `drawPet` passes them (`pet-app.js:1094-1103`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawOpts {
    /// The cat's ground point in surface CSS px (`c.x`, `c.y`); `draw_item` translates there.
    pub x: f64,
    pub y: f64,
    /// `opts.view` = `[0, 0, W, H]` in surface CSS px: the MEOW bubble is clamped inside it (`rig.js:1580`).
    pub view: Rect,
    pub coat: String,
    pub scale: f64,
    /// Device pixels per CSS px at the cat's scale (`scale * dpr`): picks the fine path above 3 (`rig.js:1704-1716`).
    pub px: f64,
    pub outline: bool,
    pub shadow: bool,
    pub bones: bool,
    pub fx: Fx,
}

/// What `yarn.draw` reads (`pet-app.js:307-376`): ball centre, radius, height, spin matrix, tail points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct YarnView {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub r: f64,
    /// 3x3 spin matrix, row-major (`b.m`); the JS keeps a matrix, not a quaternion.
    pub m: [f64; 9],
    /// Trailing thread, `(x, z)` on the floor, nearest the ball first.
    pub tail: Vec<(f64, f64)>,
}

/// Click ripple, `drawRipple` (`pet-app.js:1036-1048`): `t` in seconds of its 0.48 s life, `s` the paw scale.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RippleView {
    pub x: f64,
    pub y: f64,
    pub s: f64,
    pub t: f64,
}

/// Story pickup kinds (contract C2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PickupKind {
    Cash,
    Gem,
}

/// A Story pickup (coin or gem): centre, radius, spin phase and opacity (contract C2, drawn by the render lane).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PickupView {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub kind: PickupKind,
    pub spin: f64,
    pub alpha: f64,
}

/// The toast pill (`pet-app.js:99-105`). `shown_ms` is when it started to show, `hide_ms` when it began to hide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToastView {
    pub text: String,
    pub shown_ms: f64,
    pub hide_ms: Option<f64>,
}

/// One drawable, already positioned. Yarn flags are outline, shadow.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Cat(Pose, DrawOpts),
    Yarn(YarnView, bool, bool),
    Ripple(RippleView),
    Pickup(PickupView),
}

/// One frame to compose: items sorted back to front (World does the sort), the toast, and the boxes that changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub items: Vec<Item>,
    pub toast: Option<ToastView>,
    /// This frame's boxes: `CAT_BOX` per cat, the yarn `box2`, each ripple, the toast.
    pub dirty: Vec<Rect>,
}

/// A message from the main app (contract C1).
#[derive(Debug, Clone, PartialEq)]
pub enum HostCmd {
    /// `f <msg>`: the raw fast string (`m:x,y`, `d:btn,x,y,flag`, `u:btn,x,y`, `w:dx,dy`, `v:loud`, `b:l,t,w,h`).
    Fast(String),
    /// `c <json>`: `{"silent":bool,"config":{..}}`, config keys camelCase.
    Config { silent: bool, config: serde_json::Value },
    /// `a <json>`: `{"action":name,"payload":value|null}`.
    Action { action: String, payload: serde_json::Value },
    /// Logical surface size in CSS px and the integer buffer scale (the JS `window.innerWidth/Height` and DPR).
    Resize { w: f64, h: f64, scale: f64 },
    /// `v 0|1`.
    Visible(bool),
}

/// A looped sound's wish for this frame (`pet-app.js:401-533`): purr, roll, sleep.
#[derive(Debug, Clone, PartialEq)]
pub struct LoopState {
    pub name: String,
    pub on: bool,
    pub rate: f64,
    pub gain: f64,
    pub fade_in_s: f64,
    pub fade_out_s: f64,
}

/// A one-shot sound to start now; the random rate variation is already applied.
#[derive(Debug, Clone, PartialEq)]
pub struct OneShot {
    pub name: String,
    pub rate: f64,
    pub gain: f64,
    pub stop_on_change: bool,
}

/// What the host's audio must do this frame. Semantics the host reproduces: loop on = linear ramp to `gain` over
/// `fade_in_s` from the `loopStart/loopEnd` points of `assets/sounds/loops.json`; loop off = exponential decay with time
/// constant `fade_out_s / 3`, stopped at `2 * fade_out_s`; `hush` = off with 0.05 s; master gain set every frame;
/// `enabled == false` hushes everything.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioFrame {
    /// `cfg.sound`.
    pub enabled: bool,
    /// `cfg.soundVolume`.
    pub master_gain: f64,
    /// purr, roll, sleep: every frame.
    pub loops: Vec<LoopState>,
    pub one_shots: Vec<OneShot>,
    pub stop_one_shots: Vec<String>,
    /// A 0.05 s fade-out of all loops.
    pub hush: bool,
}

/// Result of one `World::step`.
#[derive(Debug, Clone, PartialEq)]
pub struct StepOut {
    pub frame: Frame,
    pub audio: AudioFrame,
    /// The `{"t":"yarn",...}` stdout line of the JS `syncYarnHitbox` (`pet-app.js:1053-1066`), when it changed.
    pub yarn_msg: Option<serde_json::Value>,
    /// Story events (`pickup`, `act` lines, contract C2) for the host to write to stdout; empty outside Story.
    pub story_out: Vec<serde_json::Value>,
}
