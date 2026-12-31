//! The orchestration of `www/pet-app.js`: pets, roam, follow, fetch, yarn grab and demo, host messages, settings.
//! Everything here is `impl World`; the data types are in `types.rs`, the social interactions in `social.rs`.

use super::chan::{clamp, TAU, RYAW};
use super::controller::{Controller, Side};
use super::types::*;
use super::yarn::{ce, se, Yarn};
use crate::world::{coat_known, World};
use serde_json::Value;

const HERO: f64 = -std::f64::consts::PI / 4.0;
pub const ROAM_WALK: f64 = 110.0;
pub const ROAM_TROT: f64 = 300.0;
const ROAM_TROT_CHANCE: f64 = 0.4;
const ROAM_SMOOTHNESS: f64 = 3.0;
const ROAM_NAP_MS: f64 = 15000.0;
const ROAM_WAKE_STRETCH_MS: [f64; 2] = [1500.0, 5000.0];
const ROAM_OTHER_YARN_CHANCE: f64 = 0.35;
const FETCH_NEAR: f64 = 40.0;
const FOLLOW_TROT_FROM: f64 = 160.0;
const FOLLOW_WALK_BELOW: f64 = 70.0;
const SHAKE_REACH: f64 = 180.0;
const MAX_PETS: usize = 8;
const YARN_BOUNCE: f64 = 0.85;

/// JS unary plus on a string: a number, or NaN.
fn num(s: Option<&&str>) -> f64 {
    match s {
        None => f64::NAN,
        Some(s) => {
            let t = s.trim();
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
    }
}

impl World {
    pub(crate) fn rebase_clock(&mut self, now: f64) {
        if self.clock_set {
            return;
        }
        self.clock_set = true;
        for p in self.pets.iter_mut() {
            p.roam.next_at += now;
        }
    }

    pub(crate) fn is_main(&self, pi: usize) -> bool {
        pi == 0
    }
    pub(crate) fn mode_of(&self, pi: usize) -> Mode {
        if pi == 0 { self.cfg.mode } else { self.pets[pi].mode }
    }
    pub(crate) fn user_holder(&self) -> Option<usize> {
        self.pets.iter().position(|q| q.held_yarn.is_some_and(|h| !h.is_demo))
    }
    pub(crate) fn pidx(&self, id: u32) -> Option<usize> {
        self.pets.iter().position(|p| p.id == id)
    }

    /// A new pet, not yet in `pets` (so, as in the JS, it is not "main" while its mode is applied).
    pub(crate) fn make_pet(&mut self, coat: &str, mode: Option<Mode>, scale: f64) -> Pet {
        let (w, h) = (self.w, self.h);
        let id = self.next_pet_id;
        self.next_pet_id += 1;
        let mut p = Pet {
            id,
            coat: coat.to_string(),
            mode: mode.unwrap_or(Mode::Roam),
            scale,
            cat: Controller::new(self.rng.clone(), w * 0.5, h * 0.55, scale),
            yarn: Yarn::new(),
            state: "idle",
            frame_cat: None,
            last_cat_pos: None,
            vel: (0.0, 0.0),
            held_yarn: None,
            yarn_under: false,
            demo: None,
            fetch: None,
            follow_dest: None,
            follow_cur: None,
            follow_trot: false,
            load_left: 0.0,
            spawn_pending: true,
            roam: Roam { next_at: 0.0, target_x: w * 0.5, target_y: h * 0.55, chasing_yarn: false, chase: None, goal: None, cur: None, napping: false },
            drive: None,
            social_at: 0.0,
            sep_at: 0.0,
        };
        p.cat.set_bounds(w, h);
        p.yarn.bounds(0.0, w, 32.0, h - 48.0, scale, true);
        // applyModeTo(p, null): the pet is not pets[0] yet, so its own `mode` counts
        let m = p.mode;
        p.cat.set_auto_sleep(m != Mode::Roam);
        p.cat.set_smoothness(if m == Mode::Roam { ROAM_SMOOTHNESS } else { 1.0 });
        if m == Mode::Sleep {
            p.fetch = None;
            p.cat.trigger("lieDown", None);
        } else if m == Mode::Roam {
            let r = self.rnd();
            p.roam.next_at = self.now_ms + 200.0 + r * 1500.0;
            p.roam.goal = None;
            p.roam.napping = false;
        }
        p
    }

    pub(crate) fn apply_mode_to(&mut self, pi: usize, prev: Option<Mode>) {
        let m = self.mode_of(pi);
        let now = self.now_ms;
        self.social_cancel(self.pets[pi].id, now);
        // Roam decides when the cat naps; the controller must not doze off between strolls on its own.
        self.pets[pi].cat.set_auto_sleep(m != Mode::Roam);
        // Roam: ease from one action into the next instead of snapping (follow mode stays quick to react).
        self.pets[pi].cat.set_smoothness(if m == Mode::Roam { ROAM_SMOOTHNESS } else { 1.0 });
        if m == Mode::Sleep {
            self.end_yarn_demo(pi);
            self.pets[pi].fetch = None;
            self.cat_trigger(pi, "lieDown", None);
        } else if m == Mode::Roam {
            // Extra cats start their first move at different times, so they don't all set off together.
            let extra = if self.is_main(pi) { 0.0 } else { self.rnd() * 1500.0 };
            self.pets[pi].roam.next_at = now + 200.0 + extra;
            self.pets[pi].roam.goal = None;
            self.pets[pi].roam.napping = false;
        } else if prev == Some(Mode::Sleep) {
            let (px, py) = (self.pointer.x, self.pointer.y);
            let d = self.apply_offset(px, py);
            self.pets[pi].follow_dest = Some(d);
            self.pets[pi].follow_cur = None;
        }
    }

    pub(crate) fn cat_trigger(&mut self, pi: usize, name: &str, ms: Option<f64>) {
        self.pets[pi].cat.trigger(name, ms);
        self.drain(pi);
    }
    pub(crate) fn cat_meow(&mut self, pi: usize, loud: f64) {
        self.pets[pi].cat.meow(loud);
        self.drain(pi);
    }

    /// A paw strike kicks any ball within reach, not only the cat's own.
    pub(crate) fn on_hit(&mut self, pi: usize, side: Side, x: f64, y: f64) {
        let now = self.now_ms;
        {
            let mut r = self.rng.lock().expect("rng");
            self.sound.paw(side == Side::Both, now, &mut r);
        }
        let scale = self.pets[pi].scale;
        if self.cfg.click_ripples {
            self.ripples.push(Ripple { x, y, t: 0.0, s: if side == Side::Both { scale * 1.35 } else { scale } });
        }
        if !self.cfg.yarn_enabled {
            return;
        }
        let s = scale;
        let yaw = self.pets[pi].frame_cat.as_ref().map_or(HERO, |c| c.pose[RYAW]);
        for q in self.pets.iter_mut() {
            let yarn = &mut q.yarn;
            let b = &mut yarn.b;
            let dx = b.x - x;
            let dz = b.z - y / se();
            let d = dx.hypot(dz);
            if d > b.r + 34.0 * s {
                continue;
            }
            let turn = match side {
                Side::Both => 0.0,
                Side::Left => -0.22,
                Side::Right => 0.22,
            };
            let a = yaw + turn;
            let k = if d > 4.0 { 0.45 / d } else { 0.0 };
            let vx = a.sin() + dx * k;
            let vz = a.cos() + dz * k;
            let hl = vx.hypot(vz);
            let l = if hl == 0.0 { 1.0 } else { hl };
            let power = (780.0 + 160.0 * s) * (if side == Side::Both { 1.4 } else { 1.0 });
            b.vx *= 0.2;
            b.vz *= 0.2;
            yarn.push((vx / l) * power, (vz / l) * power, 220.0);
        }
    }

    /// The cat's floor velocity this frame (for bumping balls); none while it carries its yarn.
    pub(crate) fn track_vel(&mut self, pi: usize, dt: f64) {
        let p = &mut self.pets[pi];
        let c = p.frame_cat.as_ref().expect("frame cat");
        let z = c.y / se();
        if p.held_yarn.is_some() || p.last_cat_pos.is_none() {
            p.vel = (0.0, 0.0);
        } else if let Some(l) = p.last_cat_pos {
            p.vel = ((c.x - l.0) / dt, (z - l.1) / dt);
        }
        p.last_cat_pos = if p.held_yarn.is_some() { None } else { Some((c.x, z)) };
    }

    pub(crate) fn bump_yarn(&mut self, pi: usize, qi: usize) {
        let (c, vel) = {
            let p = &self.pets[pi];
            (p.frame_cat.clone().expect("frame cat"), p.vel)
        };
        let s = c.scale;
        let yaw = c.pose[RYAW];
        let z = c.y / se();
        let cx = c.x + yaw.sin() * 6.0 * s;
        let cz = z + yaw.cos() * 6.0 * s;
        let yarn = &mut self.pets[qi].yarn;
        let b = &yarn.b;
        if b.y > b.r * 1.5 {
            return;
        }
        let (dx, dz) = (b.x - cx, b.z - cz);
        let hd = dx.hypot(dz);
        let d = if hd == 0.0 { 1.0 } else { hd };
        let gap = 13.0 * s + b.r;
        if d >= gap {
            return;
        }
        let (nx, nz) = (dx / d, dz / d);
        let inward = (vel.0 - b.vx) * nx + (vel.1 - b.vz) * nz;
        yarn.b.x += nx * (gap - d);
        yarn.b.z += nz * (gap - d);
        if inward > 0.0 {
            yarn.push(nx * inward * 1.15, nz * inward * 1.15, if inward > 480.0 { 95.0 } else { 0.0 });
        }
    }

    /// Ball-to-ball collisions on the floor (equal masses; a held ball doesn't give way).
    pub(crate) fn collide_balls(&mut self) {
        let n = self.pets.len();
        for i in 0..n {
            for j in (i + 1)..n {
                let (ha, hb) = (self.pets[i].held_yarn.is_some(), self.pets[j].held_yarn.is_some());
                let (a, b) = (&self.pets[i].yarn.b, &self.pets[j].yarn.b);
                if a.y > a.r * 1.5 || b.y > b.r * 1.5 {
                    continue;
                }
                if ha && hb {
                    continue;
                }
                let (dx, dz) = (b.x - a.x, b.z - a.z);
                let hd = dx.hypot(dz);
                let d = if hd == 0.0 { 1e-3 } else { hd };
                let gap = a.r + b.r;
                if d >= gap {
                    continue;
                }
                let (nx, nz, over) = (dx / d, dz / d, gap - d);
                let wa = if ha { 0.0 } else if hb { 1.0 } else { 0.5 }; // share of the overlap each ball moves
                let rel = (a.vx - b.vx) * nx + (a.vz - b.vz) * nz; // closing speed along the normal
                {
                    let a = &mut self.pets[i].yarn.b;
                    a.x -= nx * over * wa;
                    a.z -= nz * over * wa;
                }
                {
                    let b = &mut self.pets[j].yarn.b;
                    b.x += nx * over * (1.0 - wa);
                    b.z += nz * over * (1.0 - wa);
                }
                if rel <= 0.0 {
                    continue;
                }
                let jj = rel * (1.0 + YARN_BOUNCE);
                let ja = if ha { 0.0 } else if hb { jj } else { jj / 2.0 };
                let jb = if hb { 0.0 } else if ha { jj } else { jj / 2.0 };
                if ja != 0.0 {
                    self.pets[i].yarn.push(-nx * ja, -nz * ja, 0.0);
                }
                if jb != 0.0 {
                    self.pets[j].yarn.push(nx * jb, nz * jb, 0.0);
                }
            }
        }
    }

    // ------------------------------------------------------------------ Yarn grab (Alt + left drag) and demo
    fn near_yarn(&self, pi: usize, x: f64, y: f64) -> bool {
        if !self.cfg.yarn_enabled {
            return false;
        }
        let p = &self.pets[pi];
        let o = p.yarn.center();
        let b = &p.yarn.b;
        let d = (x - o.0).hypot(y - o.1);
        if b.vx.hypot(b.vz) > 25.0 && d < b.r + 120.0 {
            return true;
        }
        d < b.r + 22.0 || b.tail.iter().any(|t| (x - t.0).hypot(y - t.1 * se()) < 14.0)
    }

    /// The cat whose yarn is under (x, y). `direct`: the host saw a click on a ball, so take the closest one even if
    /// the page's last-frame position has drifted out of reach.
    fn yarn_at(&self, x: f64, y: f64, direct: bool) -> Option<usize> {
        let (mut best, mut best_d) = (None, f64::INFINITY);
        for qi in 0..self.pets.len() {
            let o = self.pets[qi].yarn.center();
            let d = (x - o.0).hypot(y - o.1);
            if (direct || self.near_yarn(qi, x, y)) && d < best_d {
                best = Some(qi);
                best_d = d;
            }
        }
        best
    }

    fn start_yarn_demo(&mut self, pi: usize) {
        let now = self.now_ms;
        if !self.cfg.yarn_enabled {
            self.cfg.yarn_enabled = true;
            let (w, h) = (self.w, self.h);
            for q in self.pets.iter_mut() {
                let s = q.scale;
                q.yarn.bounds(0.0, w, 32.0, h - 48.0, s, true);
            }
        }
        if self.pets[pi].demo.is_some() || self.pets[pi].held_yarn.is_some() {
            return;
        }
        let o = self.pets[pi].yarn.center();
        let dir = if o.0 > self.w * 0.5 { -1.0 } else { 1.0 };
        self.pets[pi].demo = Some(Demo { t: 0.0, wait: 0.0, x: o.0, y: o.1, dir, w: 340.0f64.min(self.w * 0.4), h: 130.0f64.min(self.h * 0.25) });
        self.pets[pi].cat.pointer_move(o.0, o.1, now, true);
    }

    pub(crate) fn end_yarn_demo(&mut self, pi: usize) {
        let p = &mut self.pets[pi];
        if p.demo.is_none() {
            return;
        }
        p.demo = None;
        if p.held_yarn.is_some_and(|h| h.is_demo) {
            p.held_yarn = None;
            p.cat.drop_grip();
            p.yarn.b.vx = 0.0;
            p.yarn.b.vz = 0.0;
        }
    }

    pub(crate) fn step_yarn_demo(&mut self, pi: usize, dt: f64, now: f64) {
        let Some(mut d) = self.pets[pi].demo else { return };
        let o = self.pets[pi].yarn.center();
        if self.pets[pi].held_yarn.is_none() {
            d.wait += dt;
            d.x = o.0;
            d.y = o.1;
            self.pets[pi].demo = Some(d);
            self.pets[pi].cat.pointer_move(o.0, o.1, now, true);
            let away = self.pets[pi].frame_cat.as_ref().map_or(0.0, |c| c.away);
            if away > 42.0 && d.wait < 2.6 {
                return;
            }
            let (r, sc) = (self.pets[pi].yarn.b.r, self.pets[pi].scale);
            if !self.pets[pi].cat.grab((r * 1.45) / sc, r * ce(), None, None) {
                self.end_yarn_demo(pi);
                return;
            }
            self.pets[pi].held_yarn = Some(Held { t: 0.0, is_demo: true, free_carry: false, fetching: false, t0: None, x0: 0.0, y0: 0.0 });
        }
        d.t += dt;
        let u = clamp((d.t - 0.35) / 2.9, 0.0, 1.0);
        let a = (u * u * (3.0 - 2.0 * u)) * TAU;
        let tx = clamp(d.x + d.dir * d.w * (1.0 - a.cos()) / 2.0, 60.0, self.w - 60.0);
        let ty = clamp(d.y - d.h * (1.0 - a.cos()) / 2.0 - d.h * 0.35 * a.sin(), 80.0, self.h - 80.0);
        self.pets[pi].demo = Some(d);
        self.pets[pi].cat.pointer_move(tx, ty, now, true);
        if d.t > 3.6 {
            self.end_yarn_demo(pi);
        }
    }
}
