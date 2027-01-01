//! Roam brain, fetch and follow of `www/pet-app.js:788-923` (`impl World`).

use super::app::*;
use super::chan::{clamp, TAU};
use super::controller::Side;
use super::types::*;
use crate::world::World;

impl World {
    pub(crate) fn roam_pace(&self) -> f64 {
        if self.rnd() < ROAM_TROT_CHANCE { ROAM_TROT } else { ROAM_WALK }
    }

    /// Start gliding the roam target from the cat's current hotspot towards (x, y); returns ms to arrive.
    pub(crate) fn roam_to(&mut self, pi: usize, x: f64, y: f64, speed: f64, now: f64) -> f64 {
        let sc = self.pets[pi].scale;
        let cur = self.pets[pi].frame_cat.as_ref().map_or((x, y), |c| c.hotspot);
        let pace_at = now + 1500.0 + self.rnd() * 2500.0;
        let speed = speed * self.pets[pi].speed;
        let roam = &mut self.pets[pi].roam;
        roam.cur = Some(cur);
        roam.goal = Some(Goal { x, y, speed: speed * sc, pace_at });
        (x - cur.0).hypot(y - cur.1) / (speed * sc) * 1000.0
    }

    pub(crate) fn glide_roam(&mut self, pi: usize, dt: f64, now: f64) {
        let (Some(mut goal), Some(mut cur)) = (self.pets[pi].roam.goal, self.pets[pi].roam.cur) else { return };
        let sc = self.pets[pi].scale;
        if self.pets[pi].frame_cat.as_ref().is_some_and(|c| c.away > 40.0 * sc) {
            return;
        }
        if now > goal.pace_at {
            goal.speed = self.roam_pace() * sc * self.pets[pi].speed;
            goal.pace_at = now + 1500.0 + self.rnd() * 2500.0;
        }
        let (dx, dy) = (goal.x - cur.0, goal.y - cur.1);
        let (d, step) = (dx.hypot(dy), goal.speed * dt);
        if d <= step {
            cur = (goal.x, goal.y);
        } else {
            cur.0 += (dx / d) * step;
            cur.1 += (dy / d) * step;
        }
        let mut g = (goal.x, goal.y);
        let chasing = self.pets[pi].roam.chasing_yarn;
        self.steer(pi, &mut cur, if chasing { None } else { Some(&mut g) }, dt, &[]);
        goal.x = g.0;
        goal.y = g.1;
        self.pets[pi].roam.goal = Some(goal);
        self.pets[pi].roam.cur = Some(cur);
        self.with_cat(pi, |c| c.pointer_move(cur.0, cur.1, now, true));
    }

    /// Which ball a roam chase goes after: its own, or now and then another cat's loose one.
    pub(crate) fn pick_chase(&mut self, pi: usize) -> u32 {
        let others: Vec<usize> = (0..self.pets.len()).filter(|&q| q != pi && self.pets[q].held_yarn.is_none()).collect();
        if !others.is_empty() && self.rnd() < ROAM_OTHER_YARN_CHANCE {
            let k = (self.rnd() * others.len() as f64).floor() as usize;
            return self.pets[others[k]].id;
        }
        self.pets[pi].id
    }

    pub(crate) fn cat_is_far(&self, pi: usize, x: f64, y: f64) -> bool {
        let p = &self.pets[pi];
        p.frame_cat.as_ref().map_or(true, |c| (x - c.hotspot.0).hypot(y - c.hotspot.1) > FETCH_NEAR * p.scale)
    }

    pub(crate) fn start_fetch(&mut self, pi: usize, then: Then) {
        let now = self.now_ms;
        self.social_cancel(self.pets[pi].id, now);
        self.with_cat(pi, |c| c.cancel());
        let p = &mut self.pets[pi];
        p.roam.goal = None;
        p.roam.napping = false;
        p.roam.chasing_yarn = false;
        let h = p.frame_cat.as_ref().map_or_else(|| p.yarn.center(), |c| c.hotspot);
        p.fetch = Some(Fetch { cur: h, speed: ROAM_TROT * p.scale * p.speed, then, target: None });
    }

    pub(crate) fn step_fetch(&mut self, pi: usize, dt: f64, now: f64) {
        if pi == 0 {
            self.story_tick(dt);
        }
        let Some(mut f) = self.pets[pi].fetch else { return };
        let sc = self.pets[pi].scale;
        let o = f.target.unwrap_or_else(|| self.pets[pi].yarn.center());
        if self.pets[pi].frame_cat.as_ref().map_or(true, |c| c.away <= 40.0 * sc) {
            let (dx, dy) = (o.0 - f.cur.0, o.1 - f.cur.1);
            let (d, s) = (dx.hypot(dy), f.speed * dt);
            if d <= s {
                f.cur = o;
            } else {
                f.cur.0 += (dx / d) * s;
                f.cur.1 += (dy / d) * s;
            }
        }
        self.pets[pi].fetch = Some(f);
        self.with_cat(pi, |c| c.pointer_move(f.cur.0, f.cur.1, now, true));
        let arrived = (o.0 - f.cur.0).hypot(o.1 - f.cur.1) < 12.0 * sc && self.pets[pi].frame_cat.as_ref().is_some_and(|c| c.away < 36.0);
        if !arrived {
            return;
        }
        self.pets[pi].fetch = None;
        let w = 1500.0 + self.rnd() * 1500.0;
        self.pets[pi].roam.next_at = now + w;
        if f.then == Then::Grab && self.pets[pi].held_yarn.is_some_and(|h| h.fetching) {
            let (r, ce_) = (self.pets[pi].yarn.b.r, super::yarn::ce());
            let grabbed = self.with_cat(pi, |c| c.grab((r * 1.45) / sc, r * ce_, None, None));
            let h = self.pets[pi].held_yarn.as_mut().expect("held");
            h.fetching = false;
            h.free_carry = !grabbed;
            h.t = 0.0;
        } else if f.then == Then::Swat && self.mode_of(pi) != Mode::Sleep {
            let side = if self.rnd() < 0.5 { Side::Left } else { Side::Right };
            self.with_cat(pi, |c| c.press(side, f.cur.0, f.cur.1, now, true));
        }
    }

    pub(crate) fn feel_if_near(&mut self, pi: usize, x: f64, y: f64, now: f64) {
        let sc = self.pets[pi].scale;
        let near = self.pets[pi].frame_cat.as_ref().is_some_and(|c| (x - c.hotspot.0).hypot(y - c.hotspot.1) <= SHAKE_REACH * sc);
        if near {
            self.pets[pi].cat.feel(x, y, now);
            self.drain(pi);
        }
    }

    pub(crate) fn step_follow(&mut self, pi: usize, dt: f64, now: f64) {
        let Some(dest) = self.pets[pi].follow_dest else { return };
        let Some(h) = self.pets[pi].frame_cat.as_ref().map(|c| c.hotspot) else { return };
        let sc = self.pets[pi].scale;
        let mut f = self.pets[pi].follow_cur.unwrap_or(h);
        let (dx, dy) = (dest.0 - f.0, dest.1 - f.1);
        let d = dx.hypot(dy);
        self.pets[pi].follow_cur = Some(f);
        if d < 0.5 {
            return;
        }
        if self.pets[pi].frame_cat.as_ref().is_some_and(|c| c.away > 40.0 * sc) {
            return;
        }
        let trot = self.pets[pi].follow_trot;
        if if trot { d < FOLLOW_WALK_BELOW * sc } else { d > FOLLOW_TROT_FROM * sc } {
            self.pets[pi].follow_trot = !trot;
        }
        let step = (if self.pets[pi].follow_trot { ROAM_TROT } else { ROAM_WALK }) * sc * dt * self.pets[pi].speed;
        if d <= step {
            f = dest;
        } else {
            f.0 += (dx / d) * step;
            f.1 += (dy / d) * step;
        }
        self.pets[pi].follow_cur = Some(f);
        self.with_cat(pi, |c| c.pointer_move(f.0, f.1, now, false));
    }

    pub(crate) fn step_roam(&mut self, pi: usize, now: f64, dt: f64) {
        let sc = self.pets[pi].scale;
        {
            let p = &mut self.pets[pi];
            if p.demo.is_some() || p.held_yarn.is_some() || p.fetch.is_some() {
                p.roam.goal = None;
                return;
            }
        }
        if self.social_busy(pi) {
            return;
        }
        if now < self.pets[pi].roam.next_at {
            let chase = self.pets[pi].roam.chase;
            if self.pets[pi].roam.chasing_yarn && self.cfg.yarn_enabled && chase.is_some() {
                let o = chase.and_then(|id| self.pidx(id)).map(|i| self.pets[i].yarn.center());
                let Some(o) = o else {
                    // The ball's cat left (extra cats removed): the chase has no target any more.
                    self.pets[pi].roam.chasing_yarn = false;
                    self.pets[pi].roam.goal = None;
                    return;
                };
                if self.pets[pi].roam.goal.is_none() {
                    let pace = self.roam_pace();
                    self.roam_to(pi, o.0, o.1, pace, now);
                }
                if let Some(g) = self.pets[pi].roam.goal.as_mut() {
                    g.x = o.0;
                    g.y = o.1;
                }
                let arrived = self.pets[pi].roam.cur.is_some_and(|c| (o.0 - c.0).hypot(o.1 - c.1) < 12.0 * sc);
                if arrived && self.pets[pi].frame_cat.as_ref().is_some_and(|c| c.away < 36.0) {
                    let side = if self.rnd() < 0.5 { Side::Left } else { Side::Right };
                    let cur = self.pets[pi].roam.cur.expect("cur");
                    self.with_cat(pi, |c| c.press(side, cur.0, cur.1, now, true));
                    self.pets[pi].roam.chasing_yarn = false;
                    self.pets[pi].roam.goal = None;
                    let w = 1400.0 + self.rnd() * 1800.0;
                    self.pets[pi].roam.next_at = now + w;
                }
            }
            self.glide_roam(pi, dt, now);
            return;
        }
        if self.pets[pi].roam.napping {
            self.pets[pi].roam.napping = false;
            let [lo, hi] = ROAM_WAKE_STRETCH_MS;
            let ms = lo + self.rnd() * (hi - lo);
            self.with_cat(pi, |c| c.trigger("stretch", Some(ms)));
            self.pets[pi].roam.next_at = now + ms + 400.0;
            return;
        }
        if self.social_try_start(pi, now) {
            return;
        }
        let roll = self.rnd();
        let (w, h) = (self.w, self.h);
        if self.cfg.yarn_enabled && roll < 0.32 {
            self.pets[pi].roam.chasing_yarn = true;
            let c = self.pick_chase(pi);
            self.pets[pi].roam.chase = Some(c);
            let o = self.pets[self.pidx(c).expect("chase pet")].yarn.center();
            let pace = self.roam_pace();
            let ms = self.roam_to(pi, o.0, o.1, pace, now);
            let extra = self.rnd() * 2000.0;
            self.pets[pi].roam.next_at = now + ms + 2800.0 + extra;
        } else if roll < 0.44 {
            self.pets[pi].roam.chasing_yarn = false;
            self.pets[pi].roam.goal = None;
            if self.social_try_nap(pi, now) {
                return;
            }
            self.pets[pi].roam.napping = true;
            self.with_cat(pi, |c| c.trigger("lieDown", None));
            let x = self.rnd() * 10000.0;
            self.pets[pi].roam.next_at = now + ROAM_NAP_MS + x;
        } else if roll < 0.52 {
            self.pets[pi].roam.chasing_yarn = false;
            let ox = (self.rnd() - 0.5) * 140.0;
            let oy = (self.rnd() - 0.5) * 100.0;
            let tx = clamp(self.pointer.x + ox, 80.0, w - 80.0);
            let ty = clamp(self.pointer.y + oy, 100.0, h - 90.0);
            self.pets[pi].roam.target_x = tx;
            self.pets[pi].roam.target_y = ty;
            let pace = self.roam_pace();
            let ms = self.roam_to(pi, tx, ty, pace, now);
            let extra = self.rnd() * 2400.0;
            self.pets[pi].roam.next_at = now + ms + 2600.0 + extra;
        } else if roll < 0.58 {
            self.pets[pi].roam.chasing_yarn = false;
            self.pets[pi].roam.goal = None;
            let r = self.rnd();
            let name = if r < 1.0 / 3.0 { "groom" } else if r < 2.0 / 3.0 { "stretch" } else { "purr360" };
            self.with_cat(pi, |c| c.trigger(name, None));
            let extra = if r < 1.0 / 3.0 { 0.0 } else { self.rnd() * 1800.0 };
            self.pets[pi].roam.next_at = now + if r < 1.0 / 3.0 { 4600.0 } else { 2600.0 + extra };
        } else {
            self.pets[pi].roam.chasing_yarn = false;
            let pad_x = 140.0f64.min(w * 0.12);
            let pad_top = 130.0f64.min(h * 0.14);
            let pad_bot = 100.0f64.min(h * 0.12);
            let hs = self.pets[pi].frame_cat.as_ref().map_or((w * 0.5, h * 0.55), |c| c.hotspot);
            let ang = self.rnd() * TAU;
            let dist = (220.0 + self.rnd() * 480.0) * sc;
            let tx = clamp(hs.0 + ang.cos() * dist, pad_x, pad_x.max(w - pad_x));
            let ty = clamp(hs.1 + ang.sin() * dist * 0.6, pad_top, pad_top.max(h - pad_bot));
            self.pets[pi].roam.target_x = tx;
            self.pets[pi].roam.target_y = ty;
            let pace = self.roam_pace();
            let ms = self.roam_to(pi, tx, ty, pace, now);
            let extra = self.rnd() * 3500.0;
            self.pets[pi].roam.next_at = now + ms + 2500.0 + extra;
        }
    }
}
