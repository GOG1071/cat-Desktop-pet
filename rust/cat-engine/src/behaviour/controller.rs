//! Port of `www/engine/controller.js` `create()`: turns pointer input into a living cat. Headless and deterministic;
//! the only randomness (the sit variant, the shown stretch) comes from the shared seeded stream.
//! `reducedMotion` is never on in the app, so the JS `calm` branches are not ported.

use super::chan::*;
use super::clips::{clips, ClipId, Clips, StretchKind, HIT, MEOW_DOWN, MEOW_UP, REACH_Z, RUN_STRIDE, WALK_STRIDE};
use super::rng::Rng;
use super::shake::{Kind, Read, Shake};
use std::f64::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

pub type SharedRng = Arc<Mutex<Rng>>;

const HERO: f64 = -PI / 4.0;
fn se() -> f64 {
    (22.0 * PI / 180.0).sin()
}
fn depth() -> f64 {
    se().powf(0.62)
}

// TUNE
const TOW: f64 = 0.026;
const TOW_MAX: f64 = 34.0;
const BACK: f64 = 200.0;
const BACK_LAG: f64 = 0.06;
const LEAD: [f64; 2] = [0.045, 0.115];
const LOOK: f64 = 0.12;
const TURN: f64 = 21.0;
const TURN_MAX: f64 = 17.0;
const DASH: f64 = 0.3;
const JUMP_PX: f64 = 150.0;
const WALK_ON: f64 = 20.0;
const WALK_OFF: f64 = 9.0;
const RUN_ON: f64 = 185.0;
const RUN_OFF: f64 = 130.0;
const WALK_RATE: f64 = 3.5;
const RUN_RATE: f64 = 4.6;
const STRETCH_K: [f64; 2] = [1.32, 1.8];
const EASE_WALK: f64 = 2.4;
const EASE_RUN: f64 = 2.9;
const STEP_AT: f64 = 9.0;
const STEP_MAX: f64 = 17.0;
const SETTLE_AT: f64 = 2.2;
const SIT_AFTER: f64 = 1.0;
const SLEEP_AFTER: f64 = 2.2;
const FACE_AFTER: f64 = 0.5;
const RUN_WAKE_PX: f64 = 26.0;
const FAST_WAKE: f64 = 0.26;
const COOLDOWN: f64 = 1.2;
const QUIET: f64 = 0.35;
// roll: rate [1.15, 3], px [250, 4500], quiet 0.16, finish 3.3, up 0.9, demo 1.6
const SIT_WEIGHTS: [f64; 5] = [3.0, 2.0, 2.0, 1.5, 1.5];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Both,
}
impl Side {
    fn clip(self) -> ClipId {
        match self {
            Side::Left => ClipId::PawLeft,
            Side::Right => ClipId::PawRight,
            Side::Both => ClipId::PawBoth,
        }
    }
    fn legs(self) -> &'static [usize] {
        match self {
            Side::Left => &[FLX],
            Side::Right => &[FRX],
            Side::Both => &[FLX, FRX],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gait {
    Idle,
    Walk,
    Run,
}
impl Gait {
    fn name(self) -> &'static str {
        match self {
            Gait::Idle => "idle",
            Gait::Walk => "walk",
            Gait::Run => "run",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    State { state: &'static str, prev: &'static str },
    Hit { side: Side, x: f64, y: f64 },
    Meow { loud: f64 },
}

/// What `update` returns (the JS `out`).
#[derive(Debug, Clone)]
pub struct FrameCat {
    pub pose: Flat,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub state: &'static str,
    pub hotspot: (f64, f64),
    pub grip: Option<GripOut>,
    pub away: f64,
}
#[derive(Debug, Clone, Copy)]
pub struct GripOut {
    pub x: f64,
    pub y: f64,
    pub g: f64,
    pub on: bool,
}

struct Facts {
    sit_at: f64,
    rise_at: f64,
    gait: [GaitFacts; 2],
    reach: f64,
    spin: f64,
    spin0: f64,
}
struct GaitFacts {
    stride: f64,
    mid: [f64; 4],
    air: Vec<f64>,
}
impl GaitFacts {
    fn air_at(&self, ph: f64) -> f64 {
        let m = self.air.len();
        self.air[(frac(ph) * m as f64).floor() as usize % m]
    }
}

fn facts() -> &'static Facts {
    static F: OnceLock<Facts> = OnceLock::new();
    F.get_or_init(|| {
        let c = clips();
        let target = c.pose(ClipId::Sit, 0.0, HERO);
        let (mut best, mut bd) = (0.0, 1e9);
        for i in 0..=80 {
            let t = mix(0.0, 0.6, i as f64 / 80.0);
            let p = c.pose(ClipId::LieDown, t, HERO);
            let mut d = 0.0;
            for g in [G_PELVIS, G_CHEST, G_HEAD] {
                for k in 0..3 {
                    let i = GROUPS[g].1 + k;
                    d += (p[i] - target[i]).powi(2);
                }
            }
            if d < bd {
                bd = d;
                best = t;
            }
        }
        let sit_at = best;
        let idle = c.pose(ClipId::Idle, 0.0, HERO);
        let mut rise_at = 0.35;
        for i in 0..=100 {
            if c.pose(ClipId::Wake, i as f64 / 100.0, HERO)[PY] > 0.8 * idle[PY] {
                rise_at = i as f64 / 100.0;
                break;
            }
        }
        let mk = |id: ClipId, stride: f64| {
            let m = 72usize;
            let mut mid = [[1e9, -1e9]; 4];
            let mut up = Vec::new();
            for i in 0..m {
                let p = c.pose(id, i as f64 / m as f64, HERO);
                let mut low = 1e9f64;
                for (li, &l) in LEGS.iter().enumerate() {
                    low = low.min(p[l + 1]);
                    mid[li][0] = f64::min(mid[li][0], p[l + 2]);
                    mid[li][1] = f64::max(mid[li][1], p[l + 2]);
                }
                up.push(low > 0.4);
            }
            let mids = [(mid[0][0] + mid[0][1]) / 2.0, (mid[1][0] + mid[1][1]) / 2.0, (mid[2][0] + mid[2][1]) / 2.0, (mid[3][0] + mid[3][1]) / 2.0];
            let mut air = Vec::new();
            for i in 0..m {
                if !up[i] {
                    air.push(-1.0);
                    continue;
                }
                let (mut a, mut b) = (0usize, 0usize);
                while a < m && up[(i + m - a - 1) % m] {
                    a += 1;
                }
                while b < m && up[(i + b + 1) % m] {
                    b += 1;
                }
                air.push((a as f64 + 0.5) / (a + b + 1) as f64);
            }
            GaitFacts { stride, mid: mids, air }
        };
        let gait = [mk(ClipId::Walk, WALK_STRIDE), mk(ClipId::Run, RUN_STRIDE)];
        let spin = (c.pose(ClipId::Loading, 0.02, HERO)[SPPHASE] - c.pose(ClipId::Loading, 0.0, HERO)[SPPHASE] + 1.0) % 1.0 / 0.02 / ClipId::Loading.duration();
        Facts { sit_at, rise_at, gait, reach: REACH_Z + 1.8, spin, spin0: c.pose(ClipId::Loading, 0.0, HERO)[SPPHASE] }
    })
}

#[derive(Debug, Clone, Copy, Default)]
struct V2 {
    x: f64,
    z: f64,
}

#[derive(Debug, Clone)]
struct Ptr {
    x: f64,
    y: f64,
    t: Option<f64>,
    hist: Vec<(f64, f64, f64)>,
    seen: bool,
}

#[derive(Debug, Clone, Copy)]
struct Dash {
    v: f64,
    max: f64,
}
#[derive(Debug, Clone, Copy)]
struct Stroll {
    to: f64,
    w: f64,
}
#[derive(Debug, Clone, Copy)]
struct Auto {
    t: f64,
    dur: f64,
    r: f64,
    s: f64,
    yaw: f64,
    x: f64,
    z: f64,
    px: f64,
    py: f64,
}

/// The main clip (`main = { name, t }` plus the ad-hoc fields the JS hangs on it).
#[derive(Debug, Clone, Copy)]
struct Main {
    name: ClipId,
    t: f64,
    full: bool,
    hx: Option<f64>,
    hz: f64,
    len: f64,
    far: f64,
    v: f64,
    sum: f64,
}
impl Main {
    fn new(name: ClipId, t: f64) -> Main {
        Main { name, t, full: false, hx: None, hz: 0.0, len: 0.0, far: 0.0, v: 0.0, sum: 0.0 }
    }
}

#[derive(Debug, Clone)]
struct Paw {
    side: Side,
    t: f64,
    hit: bool,
    now: bool,
    hxz: Option<(f64, f64)>,
    mv: Option<f64>,
    chained: bool,
    cx: f64,
    cz: f64,
}
impl Paw {
    fn new(side: Side, t: f64, chained: bool) -> Paw {
        Paw { side, t, hit: false, now: false, hxz: None, mv: None, chained, cx: 0.0, cz: 0.0 }
    }
}

#[derive(Debug, Clone)]
struct Cry {
    t: f64,
    clock: f64,
    loud: f64,
    to: f64,
}

#[derive(Debug, Clone)]
struct Grip {
    on: bool,
    kind: StretchKind,
    g: f64,
    h: f64,
    dy: f64,
    off: f64,
    t: f64,
    until: f64,
    x: f64,
    z: f64,
}

#[derive(Debug, Clone, Default)]
struct Wheel {
    d: f64,
    dir: f64,
    rate: f64,
    until: f64,
    demo: f64,
}

#[derive(Debug, Clone, Copy)]
struct Bl {
    dur: f64,
    t: f64,
    fresh: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct Step {
    u: f64,
    dur: f64,
    x: f64,
    z: f64,
    h: f64,
    tx: Option<(f64, f64)>,
}
#[derive(Debug, Clone, Default)]
struct Foot {
    x: f64,
    z: f64,
    y: f64,
    rx: f64,
    rz: f64,
    h: f64,
    step: Option<Step>,
    down: bool,
    bx: f64,
    bz: f64,
    curl: f64,
    was_hit: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct Lag {
    vx: f64,
    vz: f64,
    tx: f64,
    tz: f64,
    ax: f64,
    az: f64,
}

#[derive(Debug, Clone, Copy)]
struct ShakeInfo {
    n: usize,
    kind: Option<Kind>,
    x: f64,
    y: f64,
    len: f64,
}
const NO_SHAKE: ShakeInfo = ShakeInfo { n: 0, kind: None, x: 0.0, y: 0.0, len: 0.0 };

pub struct Controller {
    rng: SharedRng,
    c: &'static Clips,
    f: &'static Facts,
    scale: f64,
    w: f64,
    hh: f64,
    pub events: Vec<Event>,
    ptr: Ptr,
    shake: Shake,
    now: f64,
    face_at: Option<(f64, f64)>,
    hold: f64,
    hold_x: f64,
    hold_z: f64,
    shake_info: ShakeInfo,
    armed: bool,
    last_shake_t: f64,
    cool_until: f64,
    cool_soft: f64,
    fired: Option<ClipId>,
    block_soft: bool,
    r: V2,
    v: V2,
    yaw: f64,
    yaw_v: f64,
    turn_sign: f64,
    want: f64,
    auto_sleep: bool,
    hp: V2,
    dash: Option<Dash>,
    pushed: f64,
    about: bool,
    push_side: f64,
    stroll: Option<Stroll>,
    auto: Option<Auto>,
    rest_next: Option<ClipId>,
    speed: f64,
    gait: Gait,
    phase: f64,
    idle_t: f64,
    slow_t: f64,
    fast_t: f64,
    satur: f64,
    hop: f64,
    leap: f64,
    still: f64,
    anchor: (f64, f64),
    grace: f64,
    main: Main,
    loading: bool,
    load_until: f64,
    spin_t: f64,
    spin_a: f64,
    paw: Option<Paw>,
    paw_q: Vec<Side>,
    waiting: Option<Vec<Side>>,
    state: &'static str,
    cry: Option<Cry>,
    grip: Option<Grip>,
    wheel: Wheel,
    cur: Flat,
    prv: Flat,
    raw: Flat,
    off: Flat,
    vel: Flat,
    blend_k: f64,
    bl: Option<Bl>,
    last_dt: f64,
    fx_phase: f64,
    eyes_phase: f64,
    lag: Lag,
    tail: (f64, f64),
    look: (f64, f64, f64, f64), // yaw, ex, ey, w
    feet: [Option<Foot>; 4],
    out: Option<FrameCat>,
    sit_var: usize,
    rest_side: f64,
}

fn stationary(n: ClipId) -> bool {
    matches!(n, ClipId::SpinFall | ClipId::Purr360)
}
fn is_rest(n: ClipId) -> bool {
    matches!(n, ClipId::Sit | ClipId::LieDown | ClipId::Sleep)
}
fn is_social(n: ClipId) -> bool {
    matches!(n, ClipId::Groom | ClipId::Nuzzle | ClipId::Stalk)
}
fn mirrored(n: ClipId) -> bool {
    matches!(n, ClipId::Sit | ClipId::Loading | ClipId::LieDown | ClipId::Sleep | ClipId::Wake | ClipId::Groom)
}
fn quintic(tt: f64, t: f64) -> (f64, f64) {
    let u = 1.0f64.min(t / tt);
    let (u3, u4, u5) = (u * u * u, u * u * u * u, u * u * u * u * u);
    (1.0 - 10.0 * u3 + 15.0 * u4 - 6.0 * u5, (u - 6.0 * u3 + 8.0 * u4 - 3.0 * u5) * tt)
}
fn soft(v: f64, m: f64) -> f64 {
    m * (v / m).tanh()
}

impl Controller {
    pub fn new(rng: SharedRng, x: f64, y: f64, scale: f64) -> Controller {
        let c = clips();
        let f = facts();
        let ptr = Ptr { x, y, t: None, hist: Vec::new(), seen: false };
        let yaw = HERO;
        let d = f.reach;
        let mut s = Controller {
            rng, c, f, scale, w: f64::INFINITY, hh: f64::INFINITY, events: Vec::new(), ptr, shake: Shake::default(), now: 0.0, face_at: None,
            hold: 0.0, hold_x: 0.0, hold_z: 0.0, shake_info: NO_SHAKE, armed: true, last_shake_t: -1e9, cool_until: -1e9, cool_soft: -1e9,
            fired: None, block_soft: false, r: V2::default(), v: V2::default(), yaw, yaw_v: 0.0, turn_sign: 0.0, want: HERO, auto_sleep: true,
            hp: V2::default(), dash: None, pushed: 0.0, about: false, push_side: 0.0, stroll: None, auto: None, rest_next: None, speed: 0.0,
            gait: Gait::Idle, phase: 0.0, idle_t: 0.0, slow_t: 0.0, fast_t: 0.0, satur: 0.0, hop: 0.0, leap: 0.0, still: 0.0, anchor: (x, y),
            grace: 0.0, main: Main::new(ClipId::Idle, 0.0), loading: false, load_until: 0.0, spin_t: 0.0, spin_a: 0.0, paw: None,
            paw_q: Vec::new(), waiting: None, state: "idle", cry: None, grip: None,
            wheel: Wheel { d: 0.0, dir: 1.0, rate: 0.0, until: -1e9, demo: -1e9 },
            cur: [0.0; N], prv: [0.0; N], raw: [0.0; N], off: [0.0; N], vel: [0.0; N], blend_k: 1.0, bl: None, last_dt: 1.0 / 60.0,
            fx_phase: 0.0, eyes_phase: 0.0, lag: Lag::default(), tail: (0.0, 0.0), look: (0.0, 0.0, 0.0, 1.0), feet: [None, None, None, None],
            out: None, sit_var: 0, rest_side: 1.0,
        };
        s.r = V2 { x: s.fx(x) - d * yaw.sin(), z: s.fz(y) - d * yaw.cos() };
        s.hp = V2 { x: s.fx(x), z: s.fz(y) };
        s.cur = c.pose(ClipId::Idle, 0.0, HERO);
        s.prv = s.cur;
        s
    }

    fn rnd(&self) -> f64 {
        self.rng.lock().expect("rng").next()
    }
    fn d(&self) -> f64 {
        self.f.reach
    }
    fn fx(&self, px: f64) -> f64 {
        px / self.scale
    }
    fn fz(&self, py: f64) -> f64 {
        py / (self.scale * se())
    }
    fn sx(&self, x: f64) -> f64 {
        x * self.scale
    }
    fn sy(&self, z: f64) -> f64 {
        z * self.scale * se()
    }

    pub fn state(&self) -> &'static str {
        self.state
    }

    // ---- blending: x(t) = new(t) + d(t), d is a quintic from (offset, relative speed) to (0, 0)
    fn blend(&mut self, dur: f64) {
        self.bl = Some(Bl { dur: dur * self.blend_k, t: 0.0, fresh: true });
    }
    fn go(&mut self, name: ClipId, dur: f64, t0: f64) {
        if stationary(self.main.name) {
            // hand the clip's own turn over to the heading
            let y = self.cur[RYAW];
            self.yaw = wrap(self.yaw + y);
            self.want = wrap(self.want + y);
            self.prv[RYAW] -= y;
            self.cur[RYAW] = 0.0;
            self.yaw_v = 0.0;
        }
        if mirrored(name) && !mirrored(self.main.name) {
            self.rest_side = if wrap(self.yaw) > 0.0 { -1.0 } else { 1.0 };
        }
        if name == ClipId::Sit && self.main.name != ClipId::Sit {
            self.sit_var = self.pick_sit();
        }
        self.main = Main::new(name, t0);
        self.blend(dur);
    }
    fn pick_sit(&self) -> usize {
        let total: f64 = SIT_WEIGHTS.iter().sum();
        let mut r = self.rnd() * total;
        for (i, w) in SIT_WEIGHTS.iter().enumerate() {
            r -= w;
            if r < 0.0 {
                return i;
            }
        }
        0
    }
    fn go0(&mut self, name: ClipId, dur: f64) {
        self.go(name, dur, 0.0);
    }

    // ---- input
    pub fn pointer_move(&mut self, x: f64, y: f64, t: f64, shake: bool) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        let mut t = if t.is_finite() { t } else { self.now };
        let (x, y) = (clamp(x, 0.0, self.w), clamp(y, 0.0, self.hh));
        let d = (x - self.ptr.x).hypot(y - self.ptr.y);
        let gap = self.ptr.t.map_or(1e9, |pt| t - pt);
        if gap < 0.0 {
            t = self.ptr.t.unwrap_or(t);
        }
        let jump = d > JUMP_PX && (gap > 70.0 || !self.ptr.seen);
        self.ptr.x = x;
        self.ptr.y = y;
        self.ptr.t = Some(t);
        self.ptr.seen = true;
        if jump {
            self.start_dash();
            self.shake.reset();
            self.ptr.hist.clear();
        }
        self.ptr.hist.push((x, y, t));
        if self.ptr.hist.len() > 400 {
            self.ptr.hist.drain(0..200);
        }
        if let Some(a) = self.auto {
            if (x - a.px).hypot(y - a.py) > 18.0 {
                self.auto = None;
            }
        }
        if jump || self.auto.is_some() {
            return;
        }
        if !shake {
            return; // a smoothed target: its path is not the user's hand
        }
        if self.shake.add(x, y, t) {
            self.judge(t);
        }
    }
    fn judge(&mut self, t: f64) {
        let r: Read = self.shake.read(t);
        self.shake_info = ShakeInfo { n: r.n, kind: r.kind, x: r.x, y: r.y, len: r.len };
        if r.n >= 2 {
            self.last_shake_t = t;
        }
        let Some(kind) = r.kind else { return };
        if self.main.name == ClipId::SpinFall || self.grip.is_some() || !self.armed || t < self.cool_until {
            return;
        }
        if kind == Kind::Soft && (self.block_soft || t < self.cool_soft || self.main.name == ClipId::Purr360) {
            return;
        }
        self.fired = Some(if kind == Kind::Hard { ClipId::SpinFall } else { ClipId::Purr360 });
        self.armed = false;
    }
    fn start_dash(&mut self) {
        let d = (self.fx(self.ptr.x) - self.r.x).hypot(self.fz(self.ptr.y) - self.r.z) - self.d();
        self.dash = Some(Dash { v: 0.0, max: clamp(d / DASH, 500.0, 9000.0) });
    }
    pub fn scroll(&mut self, dx: f64, dy: f64, t: f64) {
        let d = if dy.abs() >= dx.abs() { dy } else { dx };
        if d == 0.0 || !d.is_finite() {
            return;
        }
        self.wheel.d += clamp(d, -600.0, 600.0);
        self.wheel.dir = sign(d);
        let base = if t.is_finite() { t.min(self.now + 100.0) } else { self.now };
        self.wheel.until = self.wheel.until.max(base + 0.16 * 1000.0);
    }
    pub fn press(&mut self, side: Side, x: f64, y: f64, t: f64, shake: bool) {
        if x.is_finite() && y.is_finite() {
            self.pointer_move(x, y, t, shake);
        }
        self.auto = None;
        self.rest_next = None;
        self.still = 0.0;
        self.anchor = (self.ptr.x, self.ptr.y);
        self.grace = 0.0;
        if self.main.name == ClipId::SpinFall || self.grip.as_ref().is_some_and(|g| g.on) {
            return;
        }
        if let Some(w) = self.waiting.as_mut() {
            w.push(side);
            if w.len() > 3 {
                w.remove(0);
            }
            return;
        }
        if self.dash.is_some() {
            self.rouse(true);
            self.waiting = Some(vec![side]);
            return;
        }
        self.strike(side);
    }
    /// On its feet from whatever it was doing: straight up from sitting, a quick scramble from lying down.
    fn rouse(&mut self, quick: bool) {
        let n = self.main.name;
        if n == ClipId::Sit || n == ClipId::Loading || n == ClipId::Roll || (n == ClipId::LieDown && self.main.t < self.f.sit_at + 0.12) {
            self.up(0.17);
        } else if n == ClipId::Purr360 {
            self.up(0.14);
        } else if n == ClipId::LieDown || n == ClipId::Sleep {
            self.go0(ClipId::Wake, if n == ClipId::Sleep { 0.05 } else { 0.12 });
            self.main.full = !quick;
            if quick {
                self.hop = 1.0;
            }
        } else if n == ClipId::Wake && quick && self.main.full {
            if self.main.t > self.f.rise_at {
                self.up(0.16);
            } else {
                self.main.full = false;
            }
        }
    }
    fn up(&mut self, d: f64) {
        self.go0(ClipId::Idle, d);
        self.gait = Gait::Idle;
        self.idle_t = 0.0;
    }
    fn strike(&mut self, side: Side) {
        if self.main.name == ClipId::Purr360 {
            self.go0(ClipId::Idle, 0.12);
        }
        let n = self.main.name;
        if is_rest(n) || n == ClipId::Wake || n == ClipId::Loading || n == ClipId::Roll {
            self.go0(ClipId::Idle, 0.13);
            self.idle_t = 0.0;
            self.gait = Gait::Idle;
        }
        if self.paw.is_none() {
            self.paw = Some(Paw::new(side, 0.0, false));
            self.paw_q.clear();
            return;
        }
        if self.paw_q.len() < 3 {
            self.paw_q.push(side);
        } else {
            self.paw_q[2] = side;
        }
    }
    pub fn meow(&mut self, loud: f64) {
        if self.main.name == ClipId::SpinFall {
            return;
        }
        let loud = if loud.is_finite() { clamp(loud, 0.0, 1.0) } else { 1.0 };
        self.still = 0.0;
        self.grace = 0.0;
        self.anchor = (self.ptr.x, self.ptr.y);
        self.events.push(Event::Meow { loud });
        let n = self.main.name;
        if n == ClipId::LieDown || n == ClipId::Sleep || n == ClipId::Wake {
            self.go0(ClipId::Idle, 0.16);
            self.idle_t = 0.0;
            self.gait = Gait::Idle;
        }
        let Some(cry) = self.cry.as_mut() else {
            self.cry = Some(Cry { t: 0.0, clock: 0.0, loud, to: loud });
            return;
        };
        cry.to = loud; // again: hold it, or open up again from where the mouth is now
        if cry.t > MEOW_DOWN {
            let v = super::clips::meow_at(cry.t);
            let (mut a, mut b) = (0.05, MEOW_UP);
            for _ in 0..12 {
                let m = (a + b) / 2.0;
                if super::clips::meow_at(m) < v {
                    a = m;
                } else {
                    b = m;
                }
            }
            cry.t = a;
        } else if cry.t > MEOW_UP {
            cry.t = MEOW_UP;
        }
    }
    /// Something is being dragged: long stretch, front paws on it. Returns false while it spins and falls.
    pub fn grab(&mut self, height: f64, dy: f64, kind: Option<StretchKind>, until: Option<f64>) -> bool {
        if self.main.name == ClipId::SpinFall {
            return false;
        }
        self.auto = None;
        self.stroll = None;
        self.rest_next = None;
        self.waiting = None;
        self.paw = None;
        self.paw_q.clear();
        self.grace = 0.0;
        if self.main.name != ClipId::Idle {
            self.go0(ClipId::Idle, 0.16);
            self.idle_t = 0.0;
            self.gait = Gait::Idle;
        }
        let old = self.grip.take();
        self.grip = Some(Grip {
            on: true,
            kind: kind.unwrap_or(StretchKind::Front),
            g: old.as_ref().map_or(0.0, |o| o.g),
            h: height,
            dy,
            off: old.as_ref().map_or(0.0, |o| o.off),
            t: old.as_ref().map_or(0.0, |o| o.t),
            until: until.unwrap_or(f64::INFINITY),
            x: 0.0,
            z: 0.0,
        });
        true
    }
    pub fn drop_grip(&mut self) {
        if let Some(g) = self.grip.as_mut() {
            g.on = false;
        }
    }
    /// `trigger(name, { ms })`: `ms` is how long a `stretch` is held (default 2400).
    pub fn trigger(&mut self, name: &str, ms: Option<f64>) {
        if self.grip.as_ref().is_some_and(|g| g.until < f64::INFINITY) {
            self.drop_grip();
        }
        let Some(clip) = ClipId::from_name(name) else { return };
        self.auto = None;
        self.dash = None;
        self.stroll = None;
        self.rest_next = None;
        let side = match clip {
            ClipId::PawLeft => Some(Side::Left),
            ClipId::PawRight => Some(Side::Right),
            ClipId::PawBoth => Some(Side::Both),
            _ => None,
        };
        if let Some(s) = side {
            if self.main.name != ClipId::SpinFall {
                self.strike(s);
                self.still = 0.0;
            }
            return;
        }
        self.paw = None;
        self.paw_q.clear();
        self.waiting = None;
        if stationary(clip) {
            self.fired = Some(clip);
            self.armed = false;
            self.rest_mark();
            return;
        }
        if clip == ClipId::Meow {
            self.meow(1.0);
            return;
        }
        if clip == ClipId::Stretch {
            // a shown stretch: the long front one, or now and then one of the others
            let kind = StretchKind::ALL[(self.rnd() * 5.0).floor() as usize];
            self.rest_mark();
            let until = self.now + ms.unwrap_or(2400.0);
            self.grab(0.0, 0.0, Some(kind), Some(until));
            return;
        }
        if clip == ClipId::Roll {
            self.wheel.dir = 1.0;
            self.wheel.rate = 1800.0;
            self.wheel.demo = self.now + 1.6 * 1000.0;
            self.wheel.until = self.wheel.demo;
            self.rest_mark();
            return;
        }
        if clip == ClipId::Loading {
            self.load_until = self.now + 4000.0;
            self.rest_mark();
            return;
        }
        if clip == ClipId::Walk || clip == ClipId::Run {
            // a lap that ends where it began
            let run = clip == ClipId::Run;
            let (r, v) = if run { (135.0, 340.0) } else { (46.0, 105.0) };
            let cxs = if self.w.is_finite() { self.fx(self.w / 2.0) - self.r.x } else { 1.0 };
            let czs = if self.hh.is_finite() { self.fz(self.hh / 2.0) - self.r.z } else { 0.0 };
            let s = if cxs * self.yaw.cos() - czs * self.yaw.sin() >= 0.0 { 1.0 } else { -1.0 };
            self.rouse(true);
            if self.main.name == ClipId::SpinFall {
                return;
            }
            self.auto = Some(Auto { t: 0.0, dur: TAU * r / v, r, s, yaw: self.yaw, x: self.fx(self.ptr.x), z: self.fz(self.ptr.y), px: self.ptr.x, py: self.ptr.y });
            self.rest_mark();
            return;
        }
        self.rest_mark();
        if is_rest(clip) {
            // turn to show the face first (see update)
            if wrap(self.rest_yaw(Some(clip)) - self.yaw).abs() > 0.05 || self.main.name == ClipId::SpinFall {
                if self.main.name != ClipId::Idle {
                    self.go0(ClipId::Idle, 0.16);
                    self.idle_t = 0.0;
                }
                self.gait = Gait::Idle;
                self.rest_next = Some(clip);
                return;
            }
            self.settle_into(clip);
        } else if clip == ClipId::Idle {
            self.go0(ClipId::Idle, 0.16);
            self.idle_t = 0.0;
            self.gait = Gait::Idle;
        } else {
            self.go0(clip, 0.32);
            self.main.full = true; // wake
        }
    }
    fn rest_mark(&mut self) {
        self.still = 0.0;
        self.anchor = (self.ptr.x, self.ptr.y);
        self.grace = 24.0;
    }
    pub fn cancel(&mut self) {
        if self.grip.as_ref().is_some_and(|g| g.until < f64::INFINITY) {
            self.drop_grip();
        }
        self.fired = None;
        self.auto = None;
        self.stroll = None;
        self.rest_next = None;
        self.waiting = None;
        self.paw = None;
        self.paw_q.clear();
        let n = self.main.name;
        if is_rest(n) || n == ClipId::Wake {
            self.rouse(true);
        } else if n != ClipId::Idle {
            self.go0(ClipId::Idle, 0.2);
            self.idle_t = 0.0;
            self.gait = Gait::Idle;
        }
    }
    fn settle_into(&mut self, name: ClipId) {
        self.rest_next = None;
        self.still = if name == ClipId::Sleep { SLEEP_AFTER } else { SIT_AFTER };
        self.go0(name, if name == ClipId::LieDown { 0.16 } else { 0.32 });
    }

    /// Pointer speed over the last 50 ms (px/s); falls to zero by itself when events stop.
    fn pointer_vel(&self) -> (f64, f64) {
        let h = &self.ptr.hist;
        if h.len() < 2 {
            return (0.0, 0.0);
        }
        let t1 = self.now.max(h[h.len() - 1].2);
        let t0 = t1 - 50.0;
        let mut i = h.len() - 1;
        while i > 0 && h[i].2 > t0 {
            i -= 1;
        }
        let mut a = (h[i].0, h[i].1, h[i].2);
        if a.2 < t0 && i + 1 < h.len() {
            let b = h[i + 1];
            let u = clamp((t0 - a.2) / 1.0f64.max(b.2 - a.2), 0.0, 1.0);
            a = if b.2 - a.2 > 120.0 { b } else { (mix(a.0, b.0, u), mix(a.1, b.1, u), 0.0) };
        }
        let l = h[h.len() - 1];
        ((l.0 - a.0) / 0.05, (l.1 - a.1) / 0.05)
    }

    /// Choose a resting direction that shows the face and keeps the cat on the page.
    fn rest_yaw(&self, name: Option<ClipId>) -> f64 {
        if let Some(f) = self.face_at {
            return (self.fx(f.0) - self.r.x).atan2(self.fz(f.1) - self.r.z);
        }
        let y0 = wrap(self.yaw);
        let (lo, hi) = (-1.35, -0.5);
        let nm = name.or(self.rest_next);
        let both = nm != Some(ClipId::LieDown) && nm != Some(ClipId::Sleep);
        let in_range = |a: f64| (a > lo && a < hi) || (both && a > -hi && a < -lo);
        let clamp_r = |a: f64| if both && a > 0.0 { clamp(a, -hi + 0.25, -lo - 0.25) } else { clamp(a, lo + 0.25, hi - 0.25) };
        let off = |a: f64| {
            let x = self.sx(self.fx(self.ptr.x) - self.d() * a.sin());
            let y = self.sy(self.fz(self.ptr.y) - self.d() * a.cos());
            0.06 * 0.0f64.max(f64::max(20.0 - x / self.scale, x / self.scale - (self.w / self.scale - 20.0))) + if y > 60.0 * self.scale && y < self.hh { 0.0 } else { 50.0 }
        };
        if in_range(y0) && off(y0) == 0.0 {
            return y0;
        }
        let (mut best, mut bd) = (0.0, 1e9);
        for i in -20..=20 {
            let a = i as f64 * PI / 20.0;
            let d = wrap(a - y0).abs() + 3.0 * wrap(a - clamp_r(a)).abs() + off(a);
            if d < bd {
                bd = d;
                best = a;
            }
        }
        best
    }
}

impl Controller {
    /// Root motion, one substep.
    fn move_root(&mut self, h: f64, hh: V2, vp: V2) {
        let d_ = self.d();
        let dp = depth();
        let mut dx = hh.x - self.r.x;
        let mut dz = hh.z - self.r.z;
        let mut d = dx.hypot(dz);
        if d == 0.0 {
            d = 1e-6;
        }
        let ps = vp.x.hypot(vp.z * dp);
        // the pointer has clearly turned back: face that way at once and let it come past, instead of trotting backwards
        if !self.about && self.pushed > 7.0 && ps > 110.0 && self.hold == 0.0 && self.stroll.is_none() {
            self.about = true;
        }
        if self.about && (ps < 70.0 || self.hold != 0.0 || (dx * vp.x + dz * vp.z) > 0.3 * d_ * vp.x.hypot(vp.z)) {
            self.about = false;
        }
        // heading
        let lead = mix(LEAD[0], LEAD[1], ss(150.0, 420.0, ps)) * (1.0 - self.hold);
        let (mut lx, mut lz) = (vp.x * lead, vp.z * lead);
        let ll = lx.hypot(lz);
        let lm = 1.6 * d_;
        if ll > lm {
            lx *= lm / ll;
            lz *= lm / ll;
        }
        let (ax, az) = (dx + lx, dz + lz);
        if is_rest(self.main.name) || is_social(self.main.name) {
            self.want = self.yaw; // sitting, lying, grooming, nuzzling: stay facing as it settled; it gets up before it turns
        } else if let Some(s) = self.stroll {
            self.want = wrap(self.want + clamp(wrap(s.to - self.want), -s.w * h, s.w * h));
        } else if self.about {
            self.want = vp.x.atan2(vp.z);
        } else if self.hold < 0.3 && ax.hypot(az) > mix(0.45, 0.2, ss(150.0, 420.0, ps)) * d_ {
            self.want = ax.atan2(az);
        }
        let mut e = wrap(self.want - self.yaw);
        if e.abs() > 2.6 && self.turn_sign == 0.0 {
            self.turn_sign = if self.yaw.sin() > 0.0 { -1.0 } else { 1.0 }; // about-turn: past the viewer, so the face shows
        }
        if e.abs() > 2.4 && self.turn_sign != 0.0 && sign(e) != self.turn_sign {
            e += TAU * self.turn_sign; // and keep to the way it began
        } else {
            self.turn_sign = if e.abs() > 0.6 { sign(e) } else { 0.0 };
        }
        let wn = TURN;
        let a = wn * wn * e - 2.0 * wn * self.yaw_v;
        self.yaw_v = clamp(self.yaw_v + a * h, -TURN_MAX, TURN_MAX);
        self.yaw = wrap(self.yaw + self.yaw_v * h);
        // translation
        let (ox, oz) = (self.r.x, self.r.z);
        if let Some(_) = self.stroll {
            // round the paw's spot; the cap only matters if something else moved the cat in the meantime
            let gx = hh.x - d_ * self.yaw.sin() - self.r.x;
            let gz = hh.z - d_ * self.yaw.cos() - self.r.z;
            let gl = gx.hypot(gz);
            let k = 1.0f64.min(700.0 * h / (if gl == 0.0 { 1.0 } else { gl }));
            self.r.x += gx * k;
            self.r.z += gz * k;
        } else if d > d_ {
            let ex = d - d_;
            let nx;
            if let Some(mut ds) = self.dash {
                ds.max = ds.max.max(ex / 0.35);
                ds.v = (ds.v + ds.max / 0.07 * h).min(ds.max).min(ex / 0.055 + 40.0);
                nx = 0.0f64.max(ex - ds.v * h);
                self.dash = if nx < 5.0 { None } else { Some(ds) };
            } else {
                nx = (ex * (-h / TOW).exp()).min(TOW_MAX);
            }
            self.r.x += dx / d * (ex - nx);
            self.r.z += dz / d * (ex - nx);
        } else {
            self.dash = None;
        }
        if self.stroll.is_none() && self.dash.is_none() {
            dx = hh.x - self.r.x;
            dz = hh.z - self.r.z;
            d = dx.hypot(dz);
            if d == 0.0 {
                d = 1e-6;
            }
            // settle: bring the paw's spot exactly under the pointer, stepping back if need be
            let (sy_, cy_) = (self.yaw.sin(), self.yaw.cos());
            let al = if d < 0.45 * d_ { 1.0 } else { ss(-0.1, 0.7, (dx * sy_ + dz * cy_) / d) };
            let gx = dx - d_ * sy_;
            let gz = dz - d_ * cy_;
            let gl = gx.hypot(gz);
            let den = gx.hypot(gz * dp);
            let cap = BACK * (gl / (if den == 0.0 { 1.0 } else { den })) * al * (1.0 - 0.92 * ss(260.0, 700.0, ps)) * (if d < d_ + 0.5 { 1.0 } else { 0.4 }) * (if self.about { 0.15 } else { 1.0 });
            let skip = ss(4.0, 13.0, self.pushed) * (1.0 - ss(95.0, 125.0, ps));
            let f = vp.x * sy_ + vp.z * cy_;
            let st = (1.0 - 0.85 * skip * ss(4.0, 25.0, -f)) * (gl * (1.0 - (-h / BACK_LAG).exp())).min(cap * h);
            if gl > 1e-6 {
                self.r.x += gx / gl * st;
                self.r.z += gz / gl * st;
            }
            // pushed backwards for more than a step: skip round the paw the short way (pointer slides to its left: it turns left)
            if f < -4.0 {
                self.pushed = 60.0f64.min(self.pushed - f * h * sy_.hypot(cy_ * dp));
                let sd = vp.x * cy_ - vp.z * sy_;
                let cond = if sd.abs() > 0.3 * ps { self.pushed < 10.0 } else { self.push_side == 0.0 };
                if cond {
                    self.push_side = if sd.abs() > 0.3 * ps { if sd > 0.0 { -1.0 } else { 1.0 } } else if sy_ > 0.0 { 1.0 } else { -1.0 }; // if in doubt, round the front
                }
                let k = (5.5 * skip * -f).min(430.0) * h;
                self.r.x += cy_ * k * self.push_side;
                self.r.z -= sy_ * k * self.push_side;
            } else {
                self.pushed = 0.0f64.max(self.pushed - 40.0 * h - 0.0f64.max(f) * h);
                if self.pushed == 0.0 {
                    self.push_side = 0.0;
                }
            }
        }
        self.v.x = (self.r.x - ox) / h;
        self.v.z = (self.r.z - oz) / h;
    }

    /// Phase of a gait whose paws are nearest to where the paws are now.
    fn match_phase(&self, gait: Gait) -> f64 {
        let id = if gait == Gait::Walk { ClipId::Walk } else { ClipId::Run };
        let (mut best, mut bd) = (0.0, 1e9);
        let (c, s) = (self.yaw.cos(), self.yaw.sin());
        for i in 0..24 {
            let p = self.c.pose(id, i as f64 / 24.0, HERO);
            let mut d = 0.0;
            for (li, &l) in LEGS.iter().enumerate() {
                let Some(f) = self.feet[li].as_ref() else { return 0.0 };
                let (x, z) = (f.x - self.r.x, f.z - self.r.z);
                let lz = x * s + z * c;
                d += (lz - p[l + 2]).powi(2) + 2.0 * (f.y - p[l + 1]).powi(2);
            }
            if d < bd {
                bd = d;
                best = i as f64 / 24.0;
            }
        }
        best
    }
}

impl Controller {
    /// One frame. `dt` in seconds (clamped to 0.05), `t` the page clock in ms.
    pub fn update(&mut self, dt: f64, t: f64) -> FrameCat {
        let dp = depth();
        let d_ = self.d();
        let mut dt = clamp(if dt.is_nan() { 0.0 } else { dt }, 0.0, 0.05);
        self.now = if t.is_finite() { t } else { self.now + dt * 1000.0 };
        if dt < 1e-4 {
            if let Some(o) = &self.out {
                return o.clone();
            }
            dt = 1e-4;
        }
        let pv = self.pointer_vel();
        let ps = pv.0.hypot(pv.1);

        // movement and rest bookkeeping
        let moved = (self.ptr.x - self.anchor.0).hypot(self.ptr.y - self.anchor.1);
        self.still += dt;
        let need = self.grace.max(if self.main.name == ClipId::Sleep || self.main.name == ClipId::LieDown { 5.0 } else if is_rest(self.main.name) { 3.5 } else { 2.5 });
        let stirred = moved > need;
        if self.shake_info.n > 0 && self.now - self.last_shake_t > QUIET * 1000.0 {
            self.shake_info = NO_SHAKE;
        }
        if self.now - self.last_shake_t > QUIET * 1000.0 && self.now > self.cool_until && !stationary(self.main.name) {
            self.armed = true;
            self.block_soft = false; // shaking has to stop before it counts again
        }
        if self.grip.is_some() {
            self.still = 0.0;
            if self.now > self.grip.as_ref().map_or(f64::INFINITY, |g| g.until) {
                self.drop_grip();
            }
        }

        // gestures
        if let Some(n) = self.fired.take() {
            if !(n == ClipId::Purr360 && self.main.name == ClipId::SpinFall) {
                self.paw = None;
                self.paw_q.clear();
                self.waiting = None;
                self.stroll = None;
                self.auto = None;
                self.dash = None;
                self.go0(n, 0.1);
                self.main.hx = Some(if self.hold > 0.0 { self.hold_x } else { self.hp.x }); // centre of the shake, if there was one
                self.main.hz = if self.hold > 0.0 { self.hold_z } else { self.hp.z };
                self.main.len = self.fx(if self.shake_info.len != 0.0 { self.shake_info.len } else { 40.0 });
                if n == ClipId::Purr360 {
                    self.armed = true;
                    self.main.far = 0.0; // a harder shake may still knock it over
                }
                self.block_soft = true;
            }
        }
        // scrolling: curl up and roll
        if dt > 0.0 {
            let target = if self.now < self.wheel.demo { 1800.0 } else { self.wheel.d.abs() / dt };
            self.wheel.rate += (target - self.wheel.rate) * (1.0 - (-dt / 0.14).exp());
        }
        self.wheel.d = 0.0;
        let rolling = self.now < self.wheel.until;
        if rolling && self.main.name != ClipId::Roll && self.main.name != ClipId::SpinFall && self.paw.is_none() && self.waiting.is_none() && self.grip.is_none() {
            self.auto = None;
            self.stroll = None;
            self.rest_next = None;
            self.go0(ClipId::Roll, 0.15);
            self.main.v = 0.0;
            self.main.sum = 0.0;
            let side = 65.0 * PI / 180.0 * (if self.yaw.sin() > 0.0 { 1.0 } else { -1.0 }); // side on, a little towards the viewer
            if self.dash.is_none() && self.speed < WALK_ON {
                self.stroll = Some(Stroll { to: side, w: 260.0 / d_ });
            }
        }
        // main clip
        let name = self.main.name;
        let dur = name.duration();
        if name == ClipId::SpinFall {
            self.main.t += dt / dur;
            self.still = 0.0;
            self.anchor = (self.ptr.x, self.ptr.y);
            if self.main.t >= 1.0 {
                self.go0(ClipId::Idle, 0.12);
                self.gait = Gait::Idle;
                self.idle_t = 0.0;
                self.cool_until = self.now + COOLDOWN * 1000.0;
                self.armed = false;
                if (self.fx(self.ptr.x) - self.r.x).hypot(self.fz(self.ptr.y) - self.r.z) > d_ + 30.0 {
                    self.start_dash();
                }
            }
        } else if name == ClipId::Purr360 {
            self.main.t += dt / dur;
            self.still = 0.0;
            self.anchor = (self.ptr.x, self.ptr.y);
            let far = (self.fx(self.ptr.x) - self.main.hx.unwrap_or(0.0)).hypot(self.fz(self.ptr.y) - self.main.hz) > 80.0f64.max(self.main.len * 1.2);
            self.main.far = if far { self.main.far + dt } else { 0.0 };
            let gone = self.main.far > 0.14; // the pointer has really left; a swing out and back has not
            if self.main.t >= 1.0 || gone {
                self.go0(ClipId::Idle, if gone { 0.14 } else { 0.1 });
                self.gait = Gait::Idle;
                self.idle_t = 0.0;
                self.cool_soft = self.now + COOLDOWN * 1000.0;
            }
        } else if is_social(name) {
            // groom, nuzzle, stalk: play once on the spot, then stand; moving the pointer away ends it early
            self.main.t += dt / dur;
            self.still = 0.0;
            let gone = (self.ptr.x - self.anchor.0).hypot(self.ptr.y - self.anchor.1) > 60.0;
            if self.main.t >= 1.0 || gone {
                self.go0(ClipId::Idle, 0.2);
                self.gait = Gait::Idle;
                self.idle_t = 0.0;
                self.anchor = (self.ptr.x, self.ptr.y);
            }
        } else if name == ClipId::Wake {
            let full = self.main.full;
            let fast = !full;
            self.main.t += dt / (if fast { FAST_WAKE / self.f.rise_at } else { dur });
            let mt = self.main.t;
            if full && (moved > RUN_WAKE_PX.max(self.grace) || (ps > 260.0 && moved > self.grace + 8.0)) {
                self.rouse(true);
            }
            if if fast { mt >= self.f.rise_at } else { mt >= 1.0 } {
                self.go0(ClipId::Idle, if fast { 0.18 } else { 0.05 });
                self.gait = Gait::Idle;
                self.idle_t = 0.0;
                self.still = 0.0;
                self.anchor = (self.ptr.x, self.ptr.y);
                self.grace = 0.0;
            }
        } else if is_rest(name) {
            self.main.t += dt / dur;
            let mt = self.main.t;
            if stirred || (self.loading && self.paw.is_none()) {
                self.rouse(moved > RUN_WAKE_PX || ps > 260.0 || self.loading);
            } else if name == ClipId::LieDown && mt >= 1.0 {
                self.go0(ClipId::Sleep, 0.05);
            } else if name == ClipId::Sit && self.auto_sleep && self.still > SLEEP_AFTER {
                self.go(ClipId::LieDown, 0.12, self.f.sit_at);
            }
        } else if name == ClipId::Loading {
            self.main.t += dt / dur;
        } else if name == ClipId::Roll {
            self.still = 0.0;
            let v = if rolling {
                self.wheel.dir * mix(1.15, 3.0, ss(250.0, 4500.0, self.wheel.rate))
            } else {
                (if sign(self.main.v) == 0.0 { 1.0 } else { sign(self.main.v) }) * self.main.v.abs().max(3.3)
            };
            self.main.v += (v - self.main.v) * (1.0 - (-dt / 0.07).exp());
            let p0 = self.main.t - 0.9;
            self.main.t += self.main.v * dt;
            self.main.sum += self.main.v.abs() * dt;
            // over: finish the turn, then roll up onto the feet
            let p1 = self.main.t - 0.9;
            let landed = p0.floor() != p1.floor();
            if !rolling && landed && self.main.sum > 0.6 {
                self.main.t = 0.9;
                self.go0(ClipId::Idle, 0.26);
                self.gait = Gait::Idle;
                self.idle_t = 0.0;
                self.anchor = (self.ptr.x, self.ptr.y);
                self.grace = 0.0;
            }
        }
        if stirred && self.main.name != ClipId::Wake {
            self.still = 0.0;
            self.anchor = (self.ptr.x, self.ptr.y);
            self.grace = 0.0;
            if self.stroll.is_some() && moved > 0.0 {
                self.stroll = None;
            }
        }
        if self.paw.is_some() || self.dash.is_some() || self.auto.is_some() {
            self.still = self.still.min(0.05);
        }

        // the point the cat is after
        let is_load = self.loading || self.now < self.load_until;
        let shaking = self.grip.is_none() && self.shake_info.n >= 2 && !stationary(self.main.name) && self.auto.is_none();
        if let Some(g) = self.grip.as_mut() {
            g.off += ((if g.on { g.dy } else { 0.0 }) - g.off) * (1.0 - (-dt / 0.06).exp());
        }
        let px = self.fx(self.ptr.x);
        let pz = self.fz(self.ptr.y + self.grip.as_ref().map_or(0.0, |g| g.off));
        let mut vp = V2 { x: pv.0 / self.scale, z: pv.1 / (self.scale * se()) };
        let mut tt = V2 { x: px, z: pz };
        if shaking {
            let (hx, hz) = (self.fx(self.shake_info.x), self.fz(self.shake_info.y));
            if self.hold < 0.02 {
                self.hold_x = hx;
                self.hold_z = hz;
            }
            self.hold_x += (hx - self.hold_x) * (1.0 - (-dt / 0.1).exp());
            self.hold_z += (hz - self.hold_z) * (1.0 - (-dt / 0.1).exp());
            if (px - self.hold_x).hypot(pz - self.hold_z) > self.fx(self.shake_info.len) * 1.25 + 40.0 {
                self.shake_info = NO_SHAKE; // walked away
            }
        }
        self.hold += ((if shaking { 1.0 } else { 0.0 }) - self.hold) * (1.0 - (-dt / 0.05).exp());
        if self.hold < 0.003 {
            self.hold = 0.0;
        }
        if self.hold != 0.0 {
            tt.x = mix(tt.x, self.hold_x, self.hold);
            tt.z = mix(tt.z, self.hold_z, self.hold);
            vp.x *= 1.0 - self.hold;
            vp.z *= 1.0 - self.hold;
        }
        if self.main.name == ClipId::Purr360 {
            tt.x = self.main.hx.unwrap_or(0.0);
            tt.z = self.main.hz;
            vp.x = 0.0;
            vp.z = 0.0;
        }
        if let Some(mut a) = self.auto {
            a.t += dt;
            let u = 1.0f64.min(a.t / a.dur);
            let k = (u - (TAU * u).sin() / TAU * 0.35) * TAU;
            let cx = a.x + a.s * a.r * a.yaw.cos();
            let cz = a.z - a.s * a.r * a.yaw.sin();
            let a0 = a.yaw - a.s * PI / 2.0;
            let ang = a0 + a.s * k;
            let q = V2 { x: cx + a.r * ang.sin(), z: cz + a.r * ang.cos() };
            vp = V2 { x: (q.x - self.hp.x) / dt, z: (q.z - self.hp.z) / dt };
            tt = q;
            self.auto = if u >= 1.0 { None } else { Some(a) };
        }

        // turn to show the face before settling down
        if self.rest_next.is_some() && (stirred || self.main.name != ClipId::Idle) {
            self.rest_next = None;
        }
        if let Some(rn) = self.rest_next {
            if self.stroll.is_none() && (px - self.r.x - d_ * self.yaw.sin()).hypot(pz - self.r.z - d_ * self.yaw.cos()) < 6.0 {
                let y = self.rest_yaw(None);
                if wrap(y - self.yaw).abs() > 0.05 {
                    self.stroll = Some(Stroll { to: y, w: 150.0 / d_ });
                } else {
                    self.settle_into(rn);
                }
            }
        }
        let resting = self.main.name == ClipId::Idle && self.grip.is_none() && self.paw.is_none() && self.dash.is_none() && self.hold == 0.0 && self.gait == Gait::Idle && self.rest_next.is_none();
        if resting && self.stroll.is_none() && !stationary(self.main.name) && self.still > (if self.face_at.is_some() { 0.05 } else if is_load { 0.2 } else { FACE_AFTER }) {
            let y = self.rest_yaw(None);
            if wrap(y - self.yaw).abs() > 0.25 {
                self.stroll = Some(Stroll { to: y, w: 95.0 / d_ });
            }
        }
        if resting && self.stroll.is_none() && self.cry.as_ref().is_some_and(|c| c.t < 0.5) && self.yaw.cos() < 0.45 {
            self.stroll = Some(Stroll { to: self.rest_yaw(None), w: 330.0 / d_ }); // turn round: the open mouth is the point
        }
        if let Some(s) = self.stroll {
            if wrap(s.to - self.yaw).abs() < 0.03 || self.paw.is_some() {
                self.stroll = None;
            }
        }

        // root
        if self.main.name == ClipId::SpinFall && self.main.t > 0.05 && self.main.t < 0.4 {
            // unseen inside the whirl: come out of it facing the viewer
            self.yaw = wrap(self.yaw + wrap(HERO - self.yaw) * 1.0f64.min(dt / (0.4 - self.main.t) / ClipId::SpinFall.duration()));
            self.want = self.yaw;
        }
        if self.main.name != ClipId::SpinFall && !is_rest(self.main.name) && !(self.main.name == ClipId::Wake && self.main.full) {
            let n = 1.0f64.max((dt / 0.006).ceil());
            let h = dt / n;
            let (mut vx, mut vz) = (0.0, 0.0);
            let ni = n as usize;
            for i in 1..=ni {
                let u = i as f64 / n;
                self.move_root(h, V2 { x: mix(self.hp.x, tt.x, u), z: mix(self.hp.z, tt.z, u) }, vp);
                vx += self.v.x / n;
                vz += self.v.z / n;
            }
            self.v = V2 { x: vx, z: vz };
        } else {
            self.v = V2::default();
            self.yaw_v *= (-dt / 0.05).exp();
        }
        self.hp = tt;
        let (cy, syw) = (self.yaw.cos(), self.yaw.sin());
        let deep = syw.hypot(cy * 0.72);
        let fwd = self.v.x * syw + self.v.z * cy;
        let v_now = self.v.x.hypot(self.v.z);
        self.speed += (fwd.hypot(0.45 * (self.v.x * cy - self.v.z * syw)) - self.speed) * (1.0 - (-dt / 0.045).exp()); // sidesteps never turn into a gallop

        // a far tap strikes just as the cat gets there
        if self.waiting.is_some() {
            let ex = (px - self.r.x).hypot(pz - self.r.z) - d_;
            let eta = self.dash.map_or(0.0, |d| ex / d.v.max(1.0));
            if self.dash.is_none() || eta < 0.07 {
                let q = self.waiting.take().unwrap_or_default();
                for s in q {
                    self.strike(s);
                }
            }
        }

        // gait
        let pace = self.speed * deep; // up and down the page the stride is longer, so the walk holds on for longer
        if self.main.name == ClipId::Idle {
            let was = self.gait;
            if self.grip.is_some() && self.gait == Gait::Run {
                self.gait = Gait::Walk; // it does not gallop while it holds something
            }
            self.slow_t = if pace < WALK_OFF { self.slow_t + dt } else { 0.0 };
            if self.gait == Gait::Run {
                if pace < RUN_OFF {
                    self.gait = if pace < WALK_ON { Gait::Idle } else { Gait::Walk };
                }
            } else if pace > RUN_ON && self.grip.is_none() && {
                self.fast_t += dt;
                self.fast_t > 0.07 * (1.0 - ss(190.0, 290.0, pace))
            } {
                self.gait = Gait::Run;
            } else if self.gait == Gait::Walk {
                if self.slow_t > 0.05 {
                    self.gait = Gait::Idle;
                }
            } else if pace > WALK_ON && self.stroll.is_none() {
                self.gait = Gait::Walk;
            }
            if pace <= RUN_ON {
                self.fast_t = 0.0;
            }
            if self.gait != was {
                if self.gait == Gait::Idle {
                    self.idle_t = 0.0;
                    self.blend(0.17);
                } else {
                    self.phase = self.match_phase(self.gait);
                    self.blend(if was == Gait::Idle { 0.13 } else { 0.11 });
                }
            }
            if self.gait == Gait::Idle {
                self.idle_t += dt / ClipId::Idle.duration();
            }
        }
        let mut stretch_k = 1.0;
        self.satur = 0.0;
        let mut lp = 0.0;
        if self.main.name == ClipId::Idle && self.gait != Gait::Idle {
            let gi = if self.gait == Gait::Walk { 0 } else { 1 };
            let g = &self.f.gait[gi];
            let cap_r = if self.gait == Gait::Walk { WALK_RATE } else { RUN_RATE };
            let longest = mix(STRETCH_K[0], STRETCH_K[1], cy.powi(4));
            let ease = if self.gait == Gait::Walk { EASE_WALK } else { EASE_RUN };
            stretch_k = clamp(self.speed / (g.stride * ease), 1.0, longest);
            let mut rate = (if fwd.abs() > 0.4 * v_now { fwd } else { 0.0 }) / (g.stride * stretch_k); // sidesteps are left to the paws
            let top = cap_r * 1.02;
            self.satur = if self.gait == Gait::Run { ss(1.0, 1.25, rate.abs() / top) } else { 0.0 }; // a walk that cannot keep up takes extra steps
            if self.gait == Gait::Run && self.satur > 0.0 {
                // long leaps: hurry through the ground contacts, hang in the air
                let over = clamp(rate.abs() / top, 1.0, 4.0);
                let air = g.air_at(self.phase);
                rate = sign(rate) * (if air >= 0.0 { mix(top, 2.7, ss(1.0, 2.0, over)) } else { top * mix(1.0, 1.45, ss(1.0, 2.0, over)) });
                lp = if air >= 0.0 { (PI * air).sin() * 9.0 * ss(1.0, 2.4, over) } else { 0.0 };
            } else {
                rate = clamp(rate, -top, top);
            }
            if self.gait == Gait::Run && rate.abs() < 1.6 {
                rate = if rate < -0.3 { rate } else { 1.6 }; // braking: finish the bound
            }
            self.phase = frac(self.phase + rate * dt);
        }
        self.leap += (lp - self.leap) * (1.0 - (-dt / 0.03).exp());

        // rest progression and loading
        if self.main.name == ClipId::Idle && self.paw.is_none() && self.waiting.is_none() && self.dash.is_none() && self.auto.is_none() && self.stroll.is_none() && self.hold == 0.0 && self.gait == Gait::Idle && self.rest_next.is_none() && resting {
            if is_load {
                if self.still > 0.22 {
                    self.go0(ClipId::Loading, 0.3);
                }
            } else if self.still > SIT_AFTER {
                self.go0(ClipId::Sit, 0.34);
            }
        }
        if self.main.name == ClipId::Loading {
            if stirred {
                self.go0(ClipId::Idle, 0.16);
                self.gait = Gait::Idle;
                self.idle_t = 0.0;
            } else if !is_load {
                let t0 = self.main.t;
                self.go(ClipId::Sit, 0.2, t0 % 1.0);
                self.still = self.still.max(SIT_AFTER);
            }
        }
        self.finish_update(dt, vp, px, pz, ps, stretch_k, dp)
    }
}

impl Controller {
    #[allow(clippy::too_many_arguments)]
    fn finish_update(&mut self, dt: f64, vp: V2, px: f64, pz: f64, ps: f64, stretch_k: f64, _dp: f64) -> FrameCat {
        let c = self.c;
        let d_ = self.d();
        // ---- pose
        let n = self.main.name;
        let mut p: Flat;
        if n == ClipId::Idle {
            if self.gait == Gait::Idle {
                p = c.pose(ClipId::Idle, frac(self.idle_t), HERO);
            } else {
                let (id, gi) = if self.gait == Gait::Walk { (ClipId::Walk, 0) } else { (ClipId::Run, 1) };
                p = c.pose(id, self.phase, HERO);
                if stretch_k > 1.0 {
                    let g = &self.f.gait[gi];
                    for (li, &l) in LEGS.iter().enumerate() {
                        p[l + 2] = g.mid[li] + (p[l + 2] - g.mid[li]) * stretch_k;
                    }
                }
            }
        } else if n == ClipId::Sit {
            p = c.sit_p(self.sit_var, frac(self.main.t));
        } else {
            p = c.pose(n, if n.looping() { frac(self.main.t) } else { self.main.t.min(1.0) }, self.yaw);
        }
        if self.rest_side < 0.0 && mirrored(n) {
            p = mirror(&p);
        }

        if self.paw.is_some() {
            self.paw_layer(&mut p, dt);
        }
        if self.grip.is_some() {
            let near = self.dash.is_none() && (px - self.r.x).hypot(pz - self.r.z) < d_ + 34.0; // far away: get there first
            let bk = self.blend_k;
            let g = self.grip.as_mut().expect("grip");
            g.t += dt;
            g.g += ((if g.on && near && n == ClipId::Idle { 1.0 } else { 0.0 }) - g.g) * (1.0 - (-dt / (0.075 * bk)).exp());
            if n == ClipId::SpinFall || (!g.on && g.g < 0.01) {
                self.grip = None;
            } else {
                let st = frac(g.t / ClipId::Stretch.duration());
                let (gg, kind, h) = (g.g, g.kind, g.h);
                if kind == StretchKind::Front {
                    let s = c.stretch_at(st, h);
                    for (gi, w) in [(G_PELVIS, 0.85), (G_CHEST, 0.9), (G_HEAD, 0.9), (G_EARL, 1.0), (G_EARR, 1.0), (G_TAIL, 0.9)] {
                        for i in blk(gi) {
                            p[i] = mix(p[i], s[i], gg * w);
                        }
                    }
                    for l in [BLX, BRX] {
                        p[l + 2] += -5.0 * gg;
                    }
                    for l in [FLX, FRX] {
                        for i in l..l + 4 {
                            p[i] = mix(p[i], s[i], gg);
                        }
                    }
                } else {
                    // the whole body takes the held pose; nothing is under the paws
                    let mut s = c.stretch_kind(kind, st);
                    if wrap(self.yaw) > 0.0 {
                        s = mirror(&s);
                    }
                    for gi in [G_PELVIS, G_CHEST, G_HEAD, G_EARL, G_EARR, G_TAIL, 6, 7, 8, 9, G_EYES, G_MOUTH] {
                        for i in blk(gi) {
                            p[i] = mix(p[i], s[i], gg);
                        }
                    }
                    p[RSQUASH] = mix(p[RSQUASH], s[RSQUASH], gg);
                }
            }
        }
        if let Some(cry) = self.cry.as_mut() {
            cry.t += dt / ClipId::Meow.duration();
            cry.clock += dt;
            cry.loud += (cry.to - cry.loud) * (1.0 - (-dt / 0.05).exp());
            self.still = self.still.min(0.1);
            if cry.t >= 1.0 || n == ClipId::SpinFall {
                self.cry = None;
            } else {
                super::clips::scream(&mut p, super::clips::meow_at(cry.t), cry.loud, cry.clock);
            }
        }
        let leg_hit: &[usize] = match (&self.paw, &self.grip) {
            (Some(pw), _) => pw.side.legs(),
            (None, Some(g)) if g.kind == StretchKind::Front && g.g > 0.02 => Side::Both.legs(),
            _ => &[],
        };

        // blend from whatever was on screen
        for i in 0..N {
            if !is_raw(i) {
                self.raw[i] = p[i];
            }
        }
        if let Some(mut bl) = self.bl {
            if bl.fresh {
                bl.fresh = false;
                for i in 0..N {
                    if is_raw(i) {
                        continue;
                    }
                    let (mut x, mut v) = (self.cur[i] - self.raw[i], self.cur[i] - self.prv[i]);
                    if is_ang(i) {
                        x = wrap(x);
                        v = wrap(v);
                    }
                    v /= self.last_dt;
                    let lim = 3.0 * x.abs() / bl.dur;
                    self.off[i] = x;
                    self.vel[i] = if v * x > 0.0 { sign(v) * v.abs().min(lim * 0.5) } else { sign(v) * v.abs().min(lim) };
                }
            }
            bl.t += dt;
            let a = quintic(bl.dur, bl.t);
            let b = quintic(bl.dur * 1.6, bl.t); // the tail takes longer
            for i in 0..N {
                if is_raw(i) {
                    continue;
                }
                let q = if is_tail(i) { b } else { a };
                self.raw[i] += self.off[i] * q.0 + self.vel[i] * q.1;
            }
            for i in 0..N {
                if !is_raw(i) {
                    p[i] = self.raw[i];
                }
            }
            for i in [FZZZ, FHEARTS, FSTARS, FIMPL, FIMPR, FPURR, FMEOW, FLOUD, EOPEN, EHAPPY, EDIZZY] {
                p[i] = clamp01(p[i]);
            }
            for l in LEGS {
                p[l + 3] = clamp01(p[l + 3]);
                if p[RROLL] == 0.0 {
                    p[l + 1] = p[l + 1].max(0.0);
                }
            }
            self.bl = if bl.t >= bl.dur * 1.6 { None } else { Some(bl) };
        }
        self.prv = self.cur;
        for i in 0..N {
            if !is_raw(i) {
                self.cur[i] = self.raw[i];
            }
        }
        self.last_dt = dt;

        // phases that must run on through a blend
        let clip_fx = matches!(n, ClipId::Sleep | ClipId::SpinFall | ClipId::Purr360);
        self.fx_phase = if clip_fx { p[FPHASE] } else { frac(self.fx_phase + dt * 0.35) };
        p[FPHASE] = self.fx_phase;
        if n == ClipId::SpinFall {
            self.eyes_phase = p[EPHASE];
        } else {
            p[EPHASE] = self.eyes_phase;
        }
        // spinner rides on whatever the cat is doing
        let is_load = self.loading || self.now < self.load_until;
        self.spin_a += ((if is_load { 1.0 } else { 0.0 }) - self.spin_a) * (1.0 - (-dt / 0.06).exp());
        if self.spin_a < 0.004 {
            self.spin_a = 0.0;
            self.spin_t = 0.0;
        } else {
            self.spin_t += dt * self.f.spin;
        }
        p[SPALPHA] = 1.0f64.min(self.spin_a * 1.02);
        p[SPPHASE] = frac(self.f.spin0 + self.spin_t);

        self.secondary(&mut p, dt, vp, px, pz);
        // airborne moments
        self.hop = 0.0f64.max(self.hop - dt / 0.3);
        let turn_hop = 4.5 * ss(9.0, 15.0, self.yaw_v.abs()) * (if n == ClipId::Idle { 1.0 } else { 0.0 });
        let lift = self.leap + 11.0 * (PI * self.hop).sin() + turn_hop;
        if lift > 0.0 {
            p[RY] += lift;
            p[SHSCALE] *= 1.0 - 0.012 * lift;
            p[SHALPHA] *= 1.0 - 0.015 * lift;
        }

        let leg_hit_v: Vec<usize> = leg_hit.to_vec();
        self.place_feet(&mut p, dt, n, &leg_hit_v, lift);
        p[RYAW] += self.yaw;

        let s: &'static str = if n == ClipId::SpinFall {
            n.name()
        } else if let Some(pw) = &self.paw {
            pw.side.clip().name()
        } else if self.grip.as_ref().is_some_and(|g| g.on) {
            "stretch"
        } else if self.cry.is_some() {
            "meow"
        } else if n == ClipId::Purr360 || n == ClipId::Roll {
            n.name()
        } else if is_load {
            "loading"
        } else if n == ClipId::Idle {
            if self.stroll.is_some() { "walk" } else { self.gait.name() }
        } else {
            n.name()
        };
        let grip = self.grip.as_ref().filter(|g| g.g > 0.02).map(|g| GripOut { x: self.sx(g.x), y: self.sy(g.z), g: g.g, on: g.on });
        let out = FrameCat {
            pose: p,
            x: self.sx(self.r.x),
            y: self.sy(self.r.z),
            scale: self.scale,
            state: s,
            hotspot: (self.ptr.x, self.ptr.y),
            grip,
            away: (self.sx(self.r.x + d_ * self.yaw.sin()) - self.ptr.x).hypot(self.sy(self.r.z + d_ * self.yaw.cos()) - self.ptr.y),
        };
        self.out = Some(out.clone());
        if s != self.state {
            let prev = self.state;
            self.state = s;
            self.events.push(Event::State { state: s, prev });
        }
        if let Some(pw) = self.paw.as_mut() {
            if pw.now {
                pw.now = false;
                let side = pw.side;
                self.events.push(Event::Hit { side, x: self.ptr.x, y: self.ptr.y });
            }
        }
        out
    }

    /// A swat laid over whatever the body is doing.
    fn paw_layer(&mut self, p: &mut Flat, dt: f64) {
        let c = self.c;
        let hit = HIT;
        let (hurry, qlen) = (if self.paw_q.is_empty() { 1.0 } else { 1.7 }, self.paw_q.len());
        {
            let pw = self.paw.as_mut().expect("paw");
            let dur = pw.side.clip().duration();
            pw.t += dt / dur * (if pw.t < hit { hurry } else { hurry * 1.25 });
            if pw.t >= hit && !pw.hit {
                pw.hit = true;
                pw.now = true;
                pw.hxz = Some((self.hp.x, self.hp.z));
            }
        }
        if qlen > 0 {
            let pw = self.paw.as_ref().expect("paw");
            if pw.hit && !pw.now && pw.t > hit + 0.08 {
                let side = self.paw_q.remove(0);
                self.paw = Some(Paw::new(side, 0.1, true));
                self.blend(0.07);
            }
        }
        let pw = self.paw.as_mut().expect("paw");
        if pw.t >= 1.0 {
            self.paw = None;
            self.still = 0.0;
            return;
        }
        let id = pw.side.clip();
        let a = c.pose(id, pw.t, self.yaw);
        let z = c.pose(id, 0.0, self.yaw);
        let legs = pw.side.legs();
        let mv = if self.gait == Gait::Idle { 0.0 } else { 1.0 };
        pw.mv = Some(match pw.mv {
            None => mv,
            Some(m) => m + (mv - m) * (1.0 - (-dt / 0.05).exp()),
        });
        let e = (if pw.chained { 1.0 } else { ss(0.0, 0.1, pw.t) }) * (1.0 - ss(0.76, 1.0, pw.t));
        let q = pw.mv.unwrap_or(0.0);
        for gi in 0..16 {
            if gi == G_SPINNER || gi == G_SHADOW {
                continue;
            }
            let (_, start, _) = GROUPS[gi];
            let is_leg = (6..10).contains(&gi);
            if is_leg && legs.contains(&start) {
                for i in blk(gi) {
                    p[i] = mix(p[i], a[i], e);
                }
                continue;
            }
            let w = if gi == G_FX {
                1.0
            } else if is_leg {
                1.0 - q
            } else if gi == G_PELVIS {
                1.0 - 0.55 * q
            } else if gi == G_ROOT {
                1.0 - 0.6 * q
            } else if gi == G_CHEST {
                1.0 - 0.3 * q
            } else {
                1.0 - 0.15 * q
            };
            for i in blk(gi) {
                if gi == G_FX && i == FPHASE {
                    continue;
                }
                p[i] += (a[i] - z[i]) * w;
            }
        }
    }

    /// Weight, tail and gaze: everything that arrives a little late.
    fn secondary(&mut self, p: &mut Flat, dt: f64, vp: V2, px: f64, pz: f64) {
        let n = self.main.name;
        let free = n == ClipId::Idle;
        let target_w = if free { 1.0 } else if n == ClipId::Sit || n == ClipId::Loading { 0.25 } else { 0.0 };
        self.look.3 += (target_w - self.look.3) * (1.0 - (-dt / 0.09).exp());
        let h = dt / 4.0;
        for _ in 0..4 {
            let l = &mut self.lag;
            l.vx += (self.v.x - l.vx) * (1.0 - (-h / 0.03).exp());
            l.vz += (self.v.z - l.vz) * (1.0 - (-h / 0.03).exp());
            l.ax += ((l.vx - l.tx) * 300.0 - l.ax * 17.0) * h;
            l.az += ((l.vz - l.tz) * 300.0 - l.az * 17.0) * h;
            l.tx += l.ax * h;
            l.tz += l.az * h;
            self.tail.1 += ((clamp(self.yaw_v, -9.0, 9.0) * 0.075 - self.tail.0) * 210.0 - self.tail.1 * 13.0) * h;
            self.tail.0 += self.tail.1 * h;
        }
        let l = self.lag;
        let (c, s) = (self.yaw.cos(), self.yaw.sin());
        let (ex, ez) = (l.tx - l.vx, l.tz - l.vz);
        let w = self.look.3;
        let f = soft((ex * s + ez * c) * 0.02, 6.0) * w;
        let sd = soft((ex * c - ez * s) * 0.016, 4.0) * w;
        p[PZ] += f * 0.4;
        p[CZ] += f * 0.8;
        p[HZ] += f * 1.35;
        p[HY] -= f.abs() * 0.3;
        p[CY] -= f.abs() * 0.15;
        p[HPITCH] += f * 0.022;
        p[PX] += sd * 0.3;
        p[CX] += sd * 0.6;
        p[HX] += sd * 1.1;
        p[HROLL] -= sd * 0.02;
        p[ELP] += 0.0f64.max(-f) * 0.02;
        p[ERP] += 0.0f64.max(-f) * 0.02;
        let q = soft(self.tail.0, 0.75) * w;
        p[TSIDE] -= q * 0.6;
        p[TCSIDE] -= q * 1.5;
        p[TCUP] += soft(f * 0.05, 0.3);
        // gaze: where the pointer is going
        let gx = px + vp.x * LOOK - self.r.x;
        let gz = pz + vp.z * LOOK - self.r.z;
        let gd = gx.hypot(gz);
        let (mut ty, mut tx, mut tv) = (0.0, 0.0, 0.0);
        if free && gd > 0.5 * self.d() {
            let a = wrap(gx.atan2(gz) - self.yaw);
            ty = clamp(a, -0.85, 0.85) * (if a.abs() > 2.6 { 0.3 } else { 1.0 });
            tx = clamp(a * 1.4, -1.0, 1.0);
            tv = -clamp((self.d() - gd) / self.d(), 0.0, 0.6) + 0.35 * (if self.paw.is_some() { 1.0 } else { 0.0 }) * -1.0;
        }
        let kq = 1.0 - (-dt / 0.055).exp();
        self.look.0 += (ty * 0.8 - self.look.0) * kq;
        self.look.1 += (tx - self.look.1) * kq;
        self.look.2 += (tv - self.look.2) * kq;
        p[HYAW] += self.look.0 * w;
        p[HROLL] -= self.look.0 * 0.12 * w;
        p[ELOOKX] = clamp(p[ELOOKX] + self.look.1 * w, -1.0, 1.0);
        p[ELOOKY] = clamp(p[ELOOKY] + self.look.2 * w, -1.0, 1.0);
    }
}

impl Controller {
    /// Paws on the floor.
    fn place_feet(&mut self, p: &mut Flat, dt: f64, n: ClipId, leg_hit: &[usize], lift: f64) {
        let dp = depth();
        let d_ = self.d();
        let y = self.yaw + p[RYAW];
        let (c, s) = (y.cos(), y.sin());
        let (ox, oz) = (self.r.x + p[RX], self.r.z + p[RZ]);
        let pinned = matches!(n, ClipId::Idle | ClipId::Sit | ClipId::Loading);
        let airborne = lift > 1.2 || !pinned;
        let busy = self.feet.iter().filter(|f| f.as_ref().is_some_and(|f| f.step.is_some())).count();
        let calm_feet = self.speed < 14.0 && self.yaw_v.abs() < 0.6;
        let v_foot = self.v.x.hypot(self.v.z * dp) + self.yaw_v.abs() * 20.0;
        let dur = clamp(0.17 - v_foot * 0.0002, 0.09, 0.17);
        let mut list: Vec<(f64, usize)> = Vec::new();
        for (li, &l) in LEGS.iter().enumerate() {
            let (bx, bz) = (ox + p[l] * c + p[l + 2] * s, oz - p[l] * s + p[l + 2] * c);
            let by = p[l + 1];
            let f = self.feet[li].get_or_insert_with(|| Foot { x: bx, z: bz, y: by, rx: 0.0, rz: 0.0, h: 0.0, step: None, down: true, bx: 0.0, bz: 0.0, curl: 0.0, was_hit: false });
            f.bx = bx;
            f.bz = bz;
            f.curl = p[l + 3];
            let flying = airborne || by > 0.9 || leg_hit.contains(&l);
            if flying {
                f.step = None;
                f.down = false;
                let k = (-dt / (if leg_hit.contains(&l) { 0.03 } else if airborne { 0.05 } else { 0.04 })).exp();
                f.rx *= k;
                f.rz *= k;
                f.h *= k;
            } else if f.step.is_some() {
                let q = f.step.as_mut().expect("step");
                q.u = 1.0f64.min(q.u + dt / q.dur);
                let e = ss(0.0, 1.0, q.u);
                let k = if q.tx.is_none() { 1.0 } else { 1.0 - ss(0.35, 0.7, q.u) }; // late in the step the landing spot no longer moves
                let gx = bx + clamp(self.v.x * q.dur * 0.6, -14.0, 14.0);
                let gz = bz + clamp(self.v.z * q.dur * 0.6, -14.0, 14.0);
                let (tx, tz) = if k == 1.0 { (gx, gz) } else { let (ox_, oz_) = q.tx.unwrap_or((gx, gz)); (mix(ox_, gx, k), mix(oz_, gz, k)) };
                q.tx = Some((tx, tz));
                f.rx = mix(q.x, tx, e) - bx;
                f.rz = mix(q.z, tz, e) - bz;
                f.h = q.h * (PI * q.u).sin();
                f.curl = f.curl.max(0.5 * (PI * q.u).sin());
                if q.u >= 1.0 {
                    f.step = None;
                    f.down = true;
                    f.h = 0.0;
                }
            } else {
                if !f.down {
                    f.down = true;
                } else {
                    f.rx = f.x - bx;
                    f.rz = f.z - bz;
                }
                f.h *= (-dt / 0.03).exp();
                if self.satur > 0.0 && self.gait != Gait::Idle {
                    let k = (-dt / 0.05 * self.satur).exp();
                    f.rx *= k;
                    f.rz *= k;
                }
                list.push((f.rx.hypot(f.rz * dp), li));
            }
        }
        // who steps next: the paw that is furthest off, never both of a pair unless it cannot wait
        list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let other = [1usize, 0, 3, 2];
        let thr = if calm_feet && self.gait == Gait::Idle { SETTLE_AT } else { STEP_AT };
        let mx = STEP_MAX * (if self.gait == Gait::Run { 1.4 } else { 1.0 });
        let mut count = busy;
        for (d, li) in list {
            let other_stepping = self.feet[other[li]].as_ref().is_some_and(|f| f.step.is_some());
            if !(d > mx || (d > thr && count < 2 && !other_stepping)) {
                continue;
            }
            let f = self.feet[li].as_mut().expect("foot");
            f.step = Some(Step { u: 0.0, dur: if d > mx { dur * 0.75 } else { dur }, x: f.x, z: f.z, h: clamp(3.0 + d * 0.35, 3.0, 9.0), tx: None });
            count += 1;
        }
        for (li, &l) in LEGS.iter().enumerate() {
            let (fx_, fz_, fh);
            {
                let f = self.feet[li].as_ref().expect("foot");
                fx_ = f.bx + f.rx;
                fz_ = f.bz + f.rz;
                fh = f.h;
            }
            let (mut x, mut z, mut h) = (fx_, fz_, 0.0);
            let hit_leg = leg_hit.contains(&l);
            if self.grip.is_some() && self.paw.is_none() && hit_leg {
                // both paws stay on what they hold
                let (cc, si) = (self.yaw.cos(), self.yaw.sin());
                let gg = self.grip.as_ref().map_or(0.0, |g| g.g);
                let mut ex = self.hp.x - (self.r.x + d_ * si);
                let mut ez = self.hp.z - (self.r.z + d_ * cc);
                let el = ex.hypot(ez);
                let lim = 26.0;
                if el > lim {
                    ex *= lim / el;
                    ez *= lim / el;
                }
                if let Some(g) = self.grip.as_mut() {
                    g.x = self.r.x + d_ * si + ex;
                    g.z = self.r.z + d_ * cc + ez;
                }
                x += ex * gg;
                z += ez * gg;
                p[CX] += (ex * cc - ez * si) * 0.15 * gg;
                p[CZ] += (ex * si + ez * cc) * 0.15 * gg;
            } else if hit_leg {
                // steer the striking paw onto the hotspot
                let (side, pt, phit, phxz) = {
                    let pw = self.paw.as_ref().expect("paw");
                    (pw.side, pw.t, pw.hit, pw.hxz)
                };
                let hp = self.c.pose(side.clip(), HIT, self.yaw);
                let rx = if side.legs().len() > 1 { 0.0 } else { hp[l] };
                let rz0 = hp[l + 2];
                let part = 0.25 / side.legs().len() as f64;
                let w = ss(0.12, HIT, pt) * (1.0 - ss(0.56, 0.86, pt));
                let (cc, si) = (self.yaw.cos(), self.yaw.sin());
                let rz = rz0 + 1.8;
                let (hx, hz) = if phit { phxz.unwrap_or((self.hp.x, self.hp.z)) } else { (self.hp.x, self.hp.z) };
                let mut ex = hx - (self.r.x + rx * cc + rz * si);
                let mut ez = hz - (self.r.z - rx * si + rz * cc);
                let el = ex.hypot(ez);
                let lim = 26.0;
                if el > lim {
                    ex *= lim / el;
                    ez *= lim / el;
                }
                let (pcx, pcz) = (ex * w, ez * w);
                if let Some(pw) = self.paw.as_mut() {
                    pw.cx = pcx;
                    pw.cz = pcz;
                }
                x += pcx;
                z += pcz;
                h = 0.0;
                p[CX] += (pcx * cc - pcz * si) * part;
                p[CZ] += (pcx * si + pcz * cc) * part;
                let f = self.feet[li].as_mut().expect("foot");
                f.was_hit = true;
            } else if let Some(f) = self.feet[li].as_mut() {
                if f.was_hit {
                    f.was_hit = false;
                }
            }
            let f = self.feet[li].as_mut().expect("foot");
            f.x = x;
            f.z = z;
            f.y = p[l + 1] + fh + h;
            let (dx, dz) = (x - ox, z - oz);
            p[l] = dx * c - dz * s;
            p[l + 2] = dx * s + dz * c;
            p[l + 1] = f.y;
            p[l + 3] = f.curl;
        }
    }

    // ---- settings
    /// Move every world-space anchor of the cat by (kx, kz).
    fn shift(&mut self, kx: f64, kz: f64) {
        self.r.x += kx;
        self.r.z += kz;
        self.hp.x += kx;
        self.hp.z += kz;
        self.hold_x += kx;
        self.hold_z += kz;
        if let Some(hx) = self.main.hx.as_mut() {
            *hx += kx;
            self.main.hz += kz;
        }
        if let Some(g) = self.grip.as_mut() {
            g.x += kx;
            g.z += kz;
        }
        if let Some(a) = self.auto.as_mut() {
            a.x += kx;
            a.z += kz;
        }
        if let Some(pw) = self.paw.as_mut() {
            if let Some(h) = pw.hxz.as_mut() {
                h.0 += kx;
                h.1 += kz;
            }
        }
        for f in self.feet.iter_mut().flatten() {
            f.x += kx;
            f.z += kz;
            if let Some(st) = f.step.as_mut() {
                st.x += kx;
                st.z += kz;
                if let Some(t) = st.tx.as_mut() {
                    t.0 += kx;
                    t.1 += kz;
                }
            }
        }
    }
    pub fn set_loading(&mut self, v: bool) {
        self.loading = v;
        if !v {
            self.load_until = 0.0;
        }
    }
    pub fn set_bounds(&mut self, w: f64, h: f64) {
        self.w = if w > 0.0 { w } else { f64::INFINITY };
        self.hh = if h > 0.0 { h } else { f64::INFINITY };
        let (x, y) = (clamp(self.ptr.x, 0.0, self.w), clamp(self.ptr.y, 0.0, self.hh));
        if x != self.ptr.x || y != self.ptr.y {
            self.ptr.x = x;
            self.ptr.y = y;
            self.ptr.hist.clear();
            self.shake.reset();
            self.start_dash();
        }
    }
    /// About the hotspot.
    pub fn set_scale(&mut self, v: f64) {
        if !(v > 0.0) || v == self.scale {
            return;
        }
        let (ax, az) = (self.fx(self.ptr.x), self.fz(self.ptr.y));
        self.scale = v;
        let (kx, kz) = (self.fx(self.ptr.x) - ax, self.fz(self.ptr.y) - az);
        self.shift(kx, kz);
    }
    pub fn warp(&mut self, x: f64, y: f64) {
        let kx = self.fx(x) - self.fx(self.ptr.x);
        let kz = self.fz(y) - self.fz(self.ptr.y);
        self.ptr.x = x;
        self.ptr.y = y;
        self.ptr.hist.clear();
        self.shake.reset();
        self.shift(kx, kz);
    }
    /// Shake detection only: the real cursor, when the target the cat walks to is a smoothed one.
    pub fn feel(&mut self, x: f64, y: f64, t: f64) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        let t = if t.is_finite() { t } else { self.now };
        if self.shake.add(x, y, t) {
            self.judge(t);
        }
    }
    pub fn set_auto_sleep(&mut self, v: bool) {
        self.auto_sleep = v;
    }
    pub fn set_smoothness(&mut self, k: f64) {
        self.blend_k = if k > 0.0 { k } else { 1.0 };
    }
    pub fn face(&mut self, at: Option<(f64, f64)>) {
        self.face_at = at;
    }
    pub fn scale(&self) -> f64 {
        self.scale
    }
}
