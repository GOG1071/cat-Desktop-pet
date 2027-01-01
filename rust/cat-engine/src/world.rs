//! The state of one overlay: its cats, yarn balls, ripples, toast and sound cues (behaviour lane, phase 3).
//! `World` never draws: `step` returns a sorted `Frame` that the host composes with `render::draw_item` (D9).
//!
//! The logic is `www/pet-app.js` (orchestration, roam, follow, fetch, yarn, sound cues), `www/pet-social.js` and
//! `www/engine/controller.js`, ported in `behaviour/`. One mulberry32 stream replaces every `Math.random`.

use crate::behaviour::chan::to_pose;
use crate::behaviour::controller::{Event, SharedRng};
use crate::behaviour::rng::Rng;
use crate::behaviour::social::Act;
use crate::behaviour::sound::{voice_of, Sound};
use crate::behaviour::types::*;
use crate::behaviour::yarn::se;
use crate::contract::*;
use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};

const COATS_JSON: &str = include_str!("../assets/coats.json");

pub(crate) fn coat_known(name: &str) -> bool {
    static COATS: OnceLock<HashSet<String>> = OnceLock::new();
    COATS
        .get_or_init(|| {
            let v: serde_json::Value = serde_json::from_str(COATS_JSON).expect("assets/coats.json is valid JSON");
            v["coats"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
        })
        .contains(name)
}

/// What `World::probe` reports per cat.
#[derive(Debug, Clone)]
pub struct Probe {
    pub x: f64,
    pub y: f64,
    pub state: &'static str,
    pub hotspot: (f64, f64),
    pub yarn: (f64, f64, f64),
}

pub struct World {
    pub(crate) rng: SharedRng,
    pub(crate) cfg: Cfg,
    /// Logical surface size (CSS px) and the buffer scale (`devicePixelRatio`).
    pub(crate) w: f64,
    pub(crate) h: f64,
    pub(crate) dpr: f64,
    pub(crate) screen: ScreenMap,
    pub(crate) bounds_known: bool,
    pub(crate) pets: Vec<Pet>,
    pub(crate) next_pet_id: u32,
    pub(crate) acts: Vec<Act>,
    pub(crate) next_act_uid: u32,
    pub(crate) pointer: Pointer,
    pub(crate) ripples: Vec<Ripple>,
    pub(crate) toast: Option<ToastView>,
    pub(crate) sound: Sound,
    pub(crate) left_drag: Option<LeftDrag>,
    pub(crate) last_sent_balls: Option<Vec<[f64; 3]>>,
    pub(crate) yarn_msg: Option<serde_json::Value>,
    pub(crate) now_ms: f64,
    pub(crate) clock_set: bool,
    /// Story events for the host, handed out by `finish_out` (contract C2).
    pub story_out: Vec<serde_json::Value>,
}

impl World {
    /// `seed` seeds the one PRNG (mulberry32) that replaces every `Math.random` of the JS, in JS call order.
    pub fn new(seed: u64) -> World {
        let cfg = Cfg::default();
        let (w, h) = (1920.0, 1080.0);
        let mut world = World {
            rng: Arc::new(Mutex::new(Rng::new(seed))),
            sound: Sound::new(cfg.sound, cfg.sound_volume, &cfg.coat),
            cfg,
            w,
            h,
            dpr: 1.0,
            screen: ScreenMap { left: 0.0, top: 0.0, width: w, height: h },
            bounds_known: false,
            pets: Vec::new(),
            next_pet_id: 0,
            acts: Vec::new(),
            next_act_uid: 0,
            pointer: Pointer { x: w * 0.5, y: h * 0.5, seen: false },
            ripples: Vec::new(),
            toast: None,
            left_drag: None,
            last_sent_balls: None,
            yarn_msg: None,
            now_ms: 0.0,
            clock_set: false,
            story_out: Vec::new(),
        };
        // the main cat; extra cats arrive with the host's config
        let (coat, scale) = (world.cfg.coat.clone(), world.cfg.scale);
        let pet = world.make_pet(&coat, None, scale);
        world.pets.push(pet);
        world.sound.init();
        world
    }

    pub(crate) fn rnd(&self) -> f64 {
        self.rng.lock().expect("rng").next()
    }

    /// Applies one message from the main app at `now_ms` (the JS `performance.now()`).
    pub fn apply(&mut self, cmd: &HostCmd, now_ms: f64) {
        self.rebase_clock(now_ms);
        self.now_ms = now_ms;
        match cmd {
            HostCmd::Fast(s) => self.on_fast_message(s, now_ms),
            HostCmd::Config { silent, config } => self.apply_config(config, *silent),
            HostCmd::Action { action, payload } => self.handle_action(action, payload),
            HostCmd::Resize { w, h, scale } => self.on_resize(*w, *h, *scale),
            HostCmd::Visible(v) => self.apply_config(&serde_json::json!({ "visible": *v }), true),
        }
    }

    /// Runs the controller events a call queued, in order, as the JS listeners would have.
    pub(crate) fn drain(&mut self, pi: usize) {
        let events = std::mem::take(&mut self.pets[pi].cat.events);
        let now = self.now_ms;
        for e in events {
            match e {
                Event::State { state, prev } => {
                    self.pets[pi].state = state;
                    let mut r = self.rng.lock().expect("rng");
                    self.sound.change(state, prev, now, &mut r);
                }
                Event::Meow { loud } => {
                    let mut r = self.rng.lock().expect("rng");
                    self.sound.meow(loud, now, &mut r);
                }
                Event::Hit { side, x, y } => self.on_hit(pi, side, x, y),
            }
        }
    }

    pub(crate) fn sync_voice(&mut self) {
        self.sound.voice = voice_of(&self.cfg.coat);
        self.sound.on = self.cfg.sound;
        self.sound.volume = self.cfg.sound_volume;
    }

    /// Advances by `dt` seconds (the JS caps it at 0.05) and returns what to draw and play.
    pub fn step(&mut self, dt: f64, now_ms: f64) -> StepOut {
        self.rebase_clock(now_ms);
        self.now_ms = now_ms;
        // the 1.8 s toast timer fires before the frame
        if let Some(t) = self.toast.as_mut() {
            if t.hide_ms.is_none() && now_ms >= t.shown_ms + 1800.0 {
                t.hide_ms = Some(now_ms);
            }
            if t.hide_ms.is_some_and(|h| now_ms >= h + 220.0) {
                self.toast = None;
            }
        }
        let dt = dt.min(0.05);
        if dt <= 0.0 || dt.is_nan() {
            return self.finish_out(Vec::new(), Vec::new());
        }
        if !self.cfg.visible {
            self.sound.frame(&[], now_ms);
            self.sync_yarn_hitbox(false);
            return self.finish_out(Vec::new(), Vec::new());
        }
        let now = now_ms;
        for pi in 0..self.pets.len() {
            if self.pets[pi].load_left > 0.0 {
                let l = (self.pets[pi].load_left - dt).max(0.0);
                self.pets[pi].load_left = l;
                if l == 0.0 {
                    self.pets[pi].cat.set_loading(false);
                }
            }
            self.step_fetch(pi, dt, now);
            let m = self.mode_of(pi);
            if m == Mode::Roam {
                self.step_roam(pi, now, dt);
            }
            // Follow (and the drag reaction): chase the cursor, unless the cat is fetching, carrying or demoing;
            // then restart the chase from wherever the cat is once that ends.
            if m == Mode::Follow && self.pets[pi].fetch.is_none() && self.pets[pi].demo.is_none() && self.user_holder().is_none() {
                self.step_follow(pi, dt, now);
            } else {
                self.pets[pi].follow_cur = None;
            }
        }
        self.social_step(dt, now);

        for pi in 0..self.pets.len() {
            let fc = self.pets[pi].cat.update(dt, now);
            self.drain(pi); // the listeners see the previous frameCat, as in the JS
            self.pets[pi].frame_cat = Some(fc);
        }
        {
            let states: Vec<&'static str> = self.pets.iter().map(|p| p.state).collect();
            self.sound.frame(&states, now);
        }
        for pi in 0..self.pets.len() {
            if self.pets[pi].demo.is_some() {
                self.step_yarn_demo(pi, dt, now);
            }
        }
        let yarn_on = self.cfg.yarn_enabled;
        if yarn_on {
            for pi in 0..self.pets.len() {
                if self.pets[pi].held_yarn.is_some() {
                    self.carry_held_yarn(pi, dt);
                }
                self.track_vel(pi, dt);
            }
            // Every cat bumps every loose ball; the balls then bump each other.
            for pi in 0..self.pets.len() {
                for qi in 0..self.pets.len() {
                    if self.pets[qi].held_yarn.is_none() {
                        self.bump_yarn(pi, qi);
                    }
                }
            }
            self.collide_balls();
            for pi in 0..self.pets.len() {
                let p = &mut self.pets[pi];
                let c = p.frame_cat.as_ref().expect("frame cat");
                let b = &p.yarn.b;
                p.yarn_under = (p.held_yarn.is_some() && c.grip.is_some())
                    || (p.yarn_under && c.grip.is_some())
                    || (p.yarn_under && (b.x - c.x).hypot(b.z - c.y / se()) < 30.0 * c.scale + b.r);
                let held = p.held_yarn.is_some();
                p.yarn.step(dt, held);
            }
        }
        self.sync_yarn_hitbox(false);

        let mut items: Vec<(f64, Item)> = Vec::new();
        let mut dirty: Vec<Rect> = Vec::new();
        let mut ripple_items: Vec<Item> = Vec::new();
        for i in (0..self.ripples.len()).rev() {
            self.ripples[i].t += dt;
            if self.ripples[i].t >= 0.48 {
                self.ripples.remove(i);
            } else {
                let r = self.ripples[i];
                let u = r.t / 0.48;
                let e = 1.0 - (1.0 - u).powi(3);
                let q = r.s * (8.0 + 30.0 * e);
                dirty.push(Rect { x0: r.x - q - 4.0, y0: r.y - q - 4.0, x1: r.x + q + 4.0, y1: r.y + q + 4.0 });
                ripple_items.push(Item::Ripple(RippleView { x: r.x, y: r.y, s: r.s, t: r.t }));
            }
        }
        // Draw back to front: whatever stands lower on the screen is nearer the viewer. A ball the cat holds or lies
        // on (yarnUnder) goes just behind that cat.
        let dpr = self.dpr;
        for p in &self.pets {
            let c = p.frame_cat.as_ref().expect("frame cat");
            let opts = DrawOpts { x: c.x, y: c.y, view: Rect { x0: 0.0, y0: 0.0, x1: self.w, y1: self.h }, coat: p.coat.clone(), scale: c.scale, px: c.scale * dpr, outline: self.cfg.show_outline, shadow: self.cfg.show_shadow, bones: self.cfg.show_bones, fx: true };
            items.push((c.y, Item::Cat(to_pose(&c.pose), opts)));
            if yarn_on {
                let k = if p.yarn_under { c.y - 0.5 } else { p.yarn.b.z * se() };
                items.push((k, Item::Yarn(p.yarn.view(), self.cfg.show_outline, self.cfg.show_shadow)));
            }
            let s = c.scale;
            dirty.push(Rect { x0: c.x + CAT_BOX[0] * s, y0: c.y + CAT_BOX[1] * s, x1: c.x + CAT_BOX[2] * s, y1: c.y + CAT_BOX[3] * s });
            if yarn_on {
                let b = p.yarn.box2();
                dirty.push(Rect { x0: b[0], y0: b[1], x1: b[2], y1: b[3] });
            }
        }
        crate::behaviour::story::frame_items(self, &mut items, &mut dirty);
        items.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut all = ripple_items;
        all.extend(items.into_iter().map(|(_, i)| i));
        self.finish_out(all, dirty)
    }

    /// Test hook (not part of the frozen contract): one row per cat of the last frame, for the trace replay.
    pub fn probe(&self) -> Vec<Probe> {
        self.pets
            .iter()
            .map(|p| {
                let c = p.frame_cat.as_ref();
                Probe {
                    x: c.map_or(f64::NAN, |c| c.x),
                    y: c.map_or(f64::NAN, |c| c.y),
                    state: p.state,
                    hotspot: c.map_or((f64::NAN, f64::NAN), |c| c.hotspot),
                    yarn: (p.yarn.b.x, p.yarn.b.y, p.yarn.b.z),
                }
            })
            .collect()
    }

    fn finish_out(&mut self, items: Vec<Item>, mut dirty: Vec<Rect>) -> StepOut {
        if let Some(t) = &self.toast {
            // the pill's size depends on its text; the box is generous (the host may tighten it)
            let half = t.text.chars().count() as f64 * 9.0 / 2.0 + 16.0 + 40.0;
            dirty.push(Rect { x0: self.w / 2.0 - half, y0: self.h - 36.0 - 33.0 - 40.0, x1: self.w / 2.0 + half, y1: self.h - 36.0 + 12.0 + 40.0 });
        }
        let audio = self.sound.take();
        let yarn_msg = self.yarn_msg.take();
        let story_out = std::mem::take(&mut self.story_out);
        StepOut { frame: Frame { items, toast: self.toast.clone(), dirty }, audio, yarn_msg, story_out }
    }
}
