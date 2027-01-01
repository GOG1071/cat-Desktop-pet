//! Port of `www/pet-social.js` (`CatSocial`): cats in roam mode meeting each other. Interactions are acts over pet ids;
//! the logic is `impl World` because it drives cats, reads the cats' last frame and draws from the one random stream.

use super::app::{ROAM_TROT, ROAM_WALK};
use super::chan::clamp;
use super::controller::Side;
use super::types::*;
use crate::world::World;
use std::f64::consts::PI;

const SOCIAL_CHANCE: f64 = 0.3;
const NAP_JOIN_CHANCE: f64 = 0.7;
const HOT: f64 = 42.0;
const REST_HOT: (f64, f64) = (-29.0, 11.0);
const WEIGHTS: [(&str, f64); 5] = [("greet", 3.0), ("play", 2.0), ("chase", 2.0), ("pounce", 2.0), ("steal", 2.0)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Greet,
    Play,
    Chase,
    Pounce,
    Steal,
    Nap,
}

/// One interaction. `cats` are pet ids.
#[derive(Debug, Clone)]
pub struct Act {
    pub uid: u32,
    pub kind: Kind,
    pub cats: Vec<u32>,
    pub phase: &'static str,
    pub t0: f64,
    pub at: f64,
    pub done: Vec<usize>,
    pub nuzzle: bool,
    pub swats: i32,
    pub turn: usize,
    pub next: f64,
    pub chaser: u32,
    pub runner: u32,
    pub swaps: i32,
    pub cool_until: f64,
    pub flee_at: f64,
    pub land: (f64, f64),
    pub landed: Option<f64>,
    pub owner: u32,
    pub ball: u32,
    pub partner: u32,
    pub ignore: Vec<u32>,
    dead: bool,
}

impl Act {
    pub(crate) fn new(kind: Kind, cats: Vec<u32>) -> Act {
        Act {
            uid: 0, kind, cats, phase: "", t0: 0.0, at: 0.0, done: Vec::new(), nuzzle: false, swats: 0, turn: 0, next: 0.0,
            chaser: 0, runner: 0, swaps: 0, cool_until: 0.0, flee_at: 0.0, land: (0.0, 0.0), landed: None, owner: 0, ball: 0,
            partner: 0, ignore: Vec::new(), dead: false,
        }
    }
}

impl World {
    pub(crate) fn body(&self, pi: usize) -> (f64, f64) {
        self.pets[pi].frame_cat.as_ref().map_or((0.0, 0.0), |c| (c.x, c.y))
    }
    pub(crate) fn hot(&self, pi: usize) -> (f64, f64) {
        self.pets[pi].frame_cat.as_ref().map_or_else(|| self.body(pi), |c| c.hotspot)
    }
    pub(crate) fn dist(&self, p: usize, q: usize) -> f64 {
        let (a, b) = (self.body(p), self.body(q));
        (a.0 - b.0).hypot(a.1 - b.1)
    }
    pub(crate) fn in_act(&self, id: u32) -> bool {
        self.acts.iter().any(|a| a.cats.contains(&id))
    }
    pub(crate) fn social_busy(&self, pi: usize) -> bool {
        self.in_act(self.pets[pi].id)
    }
    pub(crate) fn roaming(&self, pi: usize) -> bool {
        let p = &self.pets[pi];
        self.mode_of(pi) == Mode::Roam && p.demo.is_none() && p.held_yarn.is_none() && p.fetch.is_none()
    }
    pub(crate) fn free(&self, pi: usize) -> bool {
        let p = &self.pets[pi];
        self.roaming(pi) && !p.roam.napping && !p.roam.chasing_yarn && !self.social_busy(pi)
    }
    pub(crate) fn asleep(&self, pi: usize) -> bool {
        self.mode_of(pi) == Mode::Sleep || (self.roaming(pi) && self.pets[pi].roam.napping && !self.social_busy(pi))
    }
    pub(crate) fn in_bounds(&self, x: f64, y: f64) -> (f64, f64) {
        (clamp(x, 80.0, 80.0f64.max(self.w - 80.0)), clamp(y, 100.0, 100.0f64.max(self.h - 90.0)))
    }
    pub(crate) fn rnd_in(&self, a: f64, b: f64) -> f64 {
        a + self.rnd() * (b - a)
    }

    pub(crate) fn drive(&mut self, pi: usize, x: f64, y: f64, speed: f64) {
        let h = self.hot(pi);
        let cur = self.pets[pi].drive.map_or(h, |d| d.cur);
        self.pets[pi].drive = Some(Drive { cur, goal: (x, y), speed });
    }

    pub(crate) fn step_drive(&mut self, pi: usize, dt: f64, now: f64, ignore: &[u32]) {
        let Some(mut d) = self.pets[pi].drive else { return };
        let sc = self.pets[pi].scale;
        let ok = self.pets[pi].frame_cat.as_ref().map_or(true, |c| c.away <= 40.0 * sc);
        if ok {
            let (dx, dy) = (d.goal.0 - d.cur.0, d.goal.1 - d.cur.1);
            let (l, s) = (dx.hypot(dy), d.speed * dt * self.pets[pi].speed);
            if l <= s {
                d.cur = d.goal;
            } else {
                d.cur.0 += (dx / l) * s;
                d.cur.1 += (dy / l) * s;
            }
            self.steer(pi, &mut d.cur, None, dt, ignore);
        }
        self.pets[pi].drive = Some(d);
        self.with_cat(pi, |c| c.pointer_move(d.cur.0, d.cur.1, now, true));
    }

    pub(crate) fn arrived(&self, pi: usize) -> bool {
        let p = &self.pets[pi];
        p.drive.is_some_and(|d| (d.goal.0 - d.cur.0).hypot(d.goal.1 - d.cur.1) < 12.0 * p.scale) && p.frame_cat.as_ref().is_some_and(|c| c.away < 36.0)
    }

    /// Keep apart: push a walking target out of other cats' bodies (and a goal off them), a few px per frame.
    pub(crate) fn steer(&self, pi: usize, cur: &mut (f64, f64), mut goal: Option<&mut (f64, f64)>, dt: f64, ignore: &[u32]) {
        let ps = self.pets[pi].scale;
        for (qi, q) in self.pets.iter().enumerate() {
            if qi == pi || q.frame_cat.is_none() || ignore.contains(&q.id) {
                continue;
            }
            let b = self.body(qi);
            let sep = 48.0 * (ps + q.scale);
            let (mut dx, mut dy) = (cur.0 - b.0, cur.1 - b.1);
            let mut d = dx.hypot(dy);
            if d < sep {
                if d < 1e-3 {
                    dx = 1.0;
                    dy = 0.0;
                    d = 1.0;
                }
                let k = (sep - d).min(500.0 * ps * dt) / d;
                cur.0 += dx * k;
                cur.1 += dy * k;
            }
            let Some(g) = goal.as_deref_mut() else { continue };
            let (mut gx, mut gy) = (g.0 - b.0, g.1 - b.1);
            let mut gd = gx.hypot(gy);
            if gd < sep {
                if gd < 1e-3 {
                    gx = 1.0;
                    gy = 0.0;
                    gd = 1.0;
                }
                g.0 = b.0 + (gx / gd) * sep;
                g.1 = b.1 + (gy / gd) * sep;
            }
        }
    }

    pub(crate) fn add_act(&mut self, mut a: Act, now: f64) -> bool {
        a.uid = self.next_act_uid;
        self.next_act_uid += 1;
        a.t0 = now;
        a.done = Vec::new();
        if self.cfg.story.on {
            // nap and steal list one cat; the other one taking part is the partner / the ball's owner
            let mut ids = a.cats.clone();
            match a.kind {
                Kind::Nap => ids.push(a.partner),
                Kind::Steal => ids.push(a.owner),
                _ => {}
            }
            let mut idx: Vec<usize> = Vec::new();
            for id in ids {
                if let Some(i) = self.pidx(id) {
                    if !idx.contains(&i) {
                        idx.push(i);
                    }
                }
            }
            let kind = match a.kind {
                Kind::Greet => "greet",
                Kind::Play => "play",
                Kind::Chase => "chase",
                Kind::Pounce => "pounce",
                Kind::Steal => "steal",
                Kind::Nap => "nap",
            };
            self.story_act(kind, &idx);
        }
        self.acts.push(a);
        true
    }

    pub(crate) fn restore(&mut self, pi: usize) {
        let k = if self.mode_of(pi) == Mode::Roam { 3.0 } else { 1.0 };
        self.pets[pi].cat.set_smoothness(k);
    }

    pub(crate) fn finish(&mut self, a: &mut Act, now: f64, hold: Option<(u32, f64)>) {
        if let Some(i) = self.acts.iter().position(|x| x.uid == a.uid) {
            self.acts.remove(i);
        }
        a.dead = true;
        for &id in &a.cats.clone() {
            let pi = self.pidx(id);
            if let Some(pi) = pi {
                self.pets[pi].cat.face(None);
                self.pets[pi].drive = None;
                self.restore(pi);
                self.pets[pi].roam.goal = None;
            }
            let h = hold.filter(|h| h.0 == id).map(|h| h.1);
            let wait = match h {
                Some(v) => v,
                None => self.rnd_in(1500.0, 3000.0),
            };
            let soc = self.rnd_in(15000.0, 25000.0);
            if let Some(pi) = pi {
                self.pets[pi].roam.next_at = now + wait;
                self.pets[pi].social_at = now + soc;
            }
        }
    }

    /// Run each of a timeline's steps once, measured from a.at.
    pub(crate) fn due(a: &mut Act, now: f64, times: &[f64]) -> Vec<usize> {
        let s = (now - a.at) / 1000.0;
        let mut out = Vec::new();
        for (i, &t) in times.iter().enumerate() {
            if s >= t && !a.done.contains(&i) {
                a.done.push(i);
                out.push(i);
            }
        }
        out
    }

    /// Meet face to face, side by side across the screen: left cat faces right.
    pub(crate) fn meet(&mut self, a: usize, b: usize, gap: f64, speed: [f64; 2]) -> Vec<u32> {
        let (ba, bb) = (self.body(a), self.body(b));
        let ((l, r), (sl, sr)) = if ba.0 <= bb.0 { ((a, b), (speed[0], speed[1])) } else { ((b, a), (speed[1], speed[0])) };
        let (bl, br) = (self.body(l), self.body(r));
        let w = self.w;
        let lo = 140.0 + gap / 2.0;
        let mx = clamp((bl.0 + br.0) / 2.0, lo, lo.max(w - 140.0 - gap / 2.0));
        let m = self.in_bounds(mx, (bl.1 + br.1) / 2.0);
        let (ls, rs) = (self.pets[l].scale, self.pets[r].scale);
        self.drive(l, m.0 - gap / 2.0 + HOT * ls, m.1, sl);
        self.drive(r, m.0 + gap / 2.0 - HOT * rs, m.1, sr);
        vec![self.pets[l].id, self.pets[r].id]
    }

    pub(crate) fn face_off(&mut self, a: &Act) {
        let (i, j) = (self.pidx(a.cats[0]), self.pidx(a.cats[1]));
        if let (Some(i), Some(j)) = (i, j) {
            let (bi, bj) = (self.body(i), self.body(j));
            self.pets[i].cat.face(Some(bj));
            self.pets[j].cat.face(Some(bi));
        }
    }

    pub(crate) fn both_arrived(&self, a: &Act) -> bool {
        a.cats.iter().all(|&id| self.pidx(id).is_some_and(|i| self.arrived(i)))
    }

    pub(crate) fn with_cat<R>(&mut self, pi: usize, f: impl FnOnce(&mut super::controller::Controller) -> R) -> R {
        let r = f(&mut self.pets[pi].cat);
        self.drain(pi);
        r
    }

    pub(crate) fn flee_point(&mut self, runner: usize, chaser: usize) -> (f64, f64) {
        let (r, c, s) = (self.body(runner), self.body(chaser), self.pets[runner].scale);
        let mut pt = (0.0, 0.0);
        for i in 0..4 {
            let ang = (r.1 - c.1).atan2(r.0 - c.0) + self.rnd_in(-0.9, 0.9) + if i > 0 { (if i % 2 == 1 { 1.0 } else { -1.0 }) * PI / 2.0 } else { 0.0 };
            let len = self.rnd_in(280.0, 480.0) * s;
            pt = self.in_bounds(r.0 + ang.cos() * len, r.1 + ang.sin() * len * 0.6);
            if (pt.0 - c.0).hypot(pt.1 - c.1) > (r.0 - c.0).hypot(r.1 - c.1) + 60.0 * s {
                break;
            }
        }
        pt
    }

    pub(crate) fn swat(&mut self, pi: usize) {
        // `Math.random() < 0.15 ? 'pawBoth' : Math.random() < 0.5 ? 'pawLeft' : 'pawRight'`
        let name = if self.rnd() < 0.15 { "pawBoth" } else if self.rnd() < 0.5 { "pawLeft" } else { "pawRight" };
        self.with_cat(pi, |c| c.trigger(name, None));
    }

    pub(crate) fn trig(&mut self, pi: usize, name: &str) {
        self.with_cat(pi, |c| c.trigger(name, None));
    }

    pub(crate) fn start_act(&mut self, kind: &str, p: usize, q: usize, now: f64) -> bool {
        let (ps, qs) = (self.pets[p].scale, self.pets[q].scale);
        match kind {
            "greet" => {
                let sp = [ROAM_WALK * ps, ROAM_WALK * qs];
                let cats = self.meet(p, q, 31.0 * (ps + qs), sp);
                let mut a = Act::new(Kind::Greet, cats);
                a.phase = "meet";
                a.nuzzle = self.rnd() < 0.7;
                self.add_act(a, now)
            }
            "play" => {
                let sp = [ROAM_TROT * ps, ROAM_TROT * qs];
                let cats = self.meet(p, q, 40.0 * (ps + qs), sp);
                let mut a = Act::new(Kind::Play, cats);
                a.phase = "meet";
                a.swats = super::types::js_round(self.rnd_in(5.0, 8.0)) as i32;
                a.turn = if self.rnd() < 0.5 { 0 } else { 1 };
                self.add_act(a, now)
            }
            "chase" => {
                let a = self.chase_of(self.pets[p].id, self.pets[q].id);
                self.add_act(a, now)
            }
            "pounce" => {
                let (s, t) = (self.body(p), self.body(q));
                let hd = (s.0 - t.0).hypot(s.1 - t.1);
                let d = if hd == 0.0 { 1.0 } else { hd };
                let (ux, uy) = ((s.0 - t.0) / d, (s.1 - t.1) / d);
                let spot = self.in_bounds(t.0 + ux * 300.0 * ps, t.1 + uy * 300.0 * ps);
                self.drive(p, spot.0 - ux * HOT * ps, spot.1 - uy * HOT * ps, ROAM_WALK * ps);
                self.pets[q].drive = None;
                let mut a = Act::new(Kind::Pounce, vec![self.pets[p].id, self.pets[q].id]);
                a.phase = "approach";
                self.add_act(a, now)
            }
            _ => {
                let mut a = Act::new(Kind::Steal, vec![self.pets[p].id]);
                a.owner = self.pets[q].id;
                a.ball = self.pets[q].roam.chase.unwrap_or(self.pets[q].id);
                a.phase = "go";
                self.add_act(a, now)
            }
        }
    }

    pub(crate) fn chase_of(&self, chaser: u32, runner: u32) -> Act {
        let mut a = Act::new(Kind::Chase, vec![chaser, runner]);
        a.chaser = chaser;
        a.runner = runner;
        a
    }

    /// `p` is choosing its next roam action: maybe start an interaction with another cat (true if it did).
    pub(crate) fn social_try_start(&mut self, p: usize, now: f64) -> bool {
        if now < self.pets[p].social_at || self.rnd() > SOCIAL_CHANCE {
            return false;
        }
        let n = self.pets.len();
        let others: Vec<usize> = (0..n).filter(|&q| q != p && self.free(q)).collect();
        let owners: Vec<usize> = if self.cfg.yarn_enabled {
            (0..n).filter(|&q| q != p && self.roaming(q) && self.pets[q].roam.chasing_yarn && self.pets[q].roam.chase.is_some() && !self.social_busy(q)).collect()
        } else {
            Vec::new()
        };
        let ps = self.pets[p].scale;
        let far: Vec<usize> = others.iter().copied().filter(|&q| {
            let d = self.dist(p, q);
            d > 420.0 * ps && d < 1100.0 * ps
        }).collect();
        let mut pool: Vec<&str> = Vec::new();
        if !others.is_empty() {
            pool.extend(["greet", "play", "chase"]);
        }
        if !far.is_empty() {
            pool.push("pounce");
        }
        if !owners.is_empty() {
            pool.push("steal");
        }
        if pool.is_empty() {
            return false;
        }
        let wt = |k: &str| WEIGHTS.iter().find(|w| w.0 == k).map_or(0.0, |w| w.1);
        let mut r = self.rnd() * pool.iter().map(|k| wt(k)).sum::<f64>();
        let mut kind = pool[0];
        for k in &pool {
            r -= wt(k);
            if r <= 0.0 {
                kind = k;
                break;
            }
        }
        let list = if kind == "pounce" { &far } else if kind == "steal" { &owners } else { &others };
        let q = list[(self.rnd() * list.len() as f64).floor() as usize];
        self.pets[p].roam.chasing_yarn = false;
        self.pets[p].roam.goal = None;
        if kind != "steal" {
            self.pets[q].roam.goal = None;
            self.with_cat(q, |c| c.cancel());
        }
        self.pets[p].social_at = now + self.rnd_in(15000.0, 25000.0);
        self.start_act(kind, p, q, now)
    }

    /// `p` wants a nap: maybe walk over and lie down beside a cat that is already asleep.
    pub(crate) fn social_try_nap(&mut self, p: usize, now: f64) -> bool {
        let n = self.pets.len();
        let ps = self.pets[p].scale;
        let sleepers: Vec<usize> = (0..n).filter(|&q| q != p && self.asleep(q) && self.dist(p, q) > 100.0 * ps).collect();
        if sleepers.is_empty() || self.rnd() > NAP_JOIN_CHANCE {
            return false;
        }
        let mut q = sleepers[0];
        for &x in &sleepers[1..] {
            if self.dist(p, x) < self.dist(p, q) {
                q = x;
            }
        }
        let b = self.body(q);
        let sgn = if self.body(p).0 <= b.0 { 1.0 } else { -1.0 };
        let spot = self.in_bounds(b.0 - sgn * 80.0 * (ps + self.pets[q].scale) / 2.0, b.1 + 4.0);
        self.drive(p, spot.0 + REST_HOT.0 * ps, spot.1 + REST_HOT.1 * ps, ROAM_WALK * ps);
        let mut a = Act::new(Kind::Nap, vec![self.pets[p].id]);
        a.partner = self.pets[q].id;
        a.ignore = vec![self.pets[p].id, self.pets[q].id];
        self.add_act(a, now)
    }

    pub(crate) fn social_cancel(&mut self, id: u32, now: f64) {
        if let Some(i) = self.acts.iter().position(|a| a.cats.contains(&id)) {
            let mut a = self.acts[i].clone();
            self.finish(&mut a, now, None);
        }
    }

    /// Every frame, before the cats update.
    pub(crate) fn social_step(&mut self, dt: f64, now: f64) {
        let uids: Vec<u32> = self.acts.iter().map(|a| a.uid).collect();
        for uid in uids {
            let Some(i) = self.acts.iter().position(|a| a.uid == uid) else { continue };
            let mut a = self.acts[i].clone();
            let gone = a.cats.iter().any(|&id| match self.pidx(id) {
                None => true,
                Some(pi) => !self.roaming(pi),
            });
            if gone {
                self.finish(&mut a, now, None);
                continue;
            }
            self.step_act(&mut a, now);
            if !a.dead {
                if let Some(i) = self.acts.iter().position(|x| x.uid == uid) {
                    self.acts[i] = a;
                }
            }
        }
        let snapshot: Vec<Act> = self.acts.clone();
        for a in &snapshot {
            let ignore = if a.ignore.is_empty() { a.cats.clone() } else { a.ignore.clone() };
            for &id in &a.cats {
                if let Some(pi) = self.pidx(id) {
                    self.step_drive(pi, dt, now, &ignore);
                }
            }
        }
        // Two idle cats on top of each other: one steps aside.
        for pi in 0..self.pets.len() {
            if !self.free(pi) || self.pets[pi].roam.goal.is_some() || now < self.pets[pi].sep_at {
                continue;
            }
            self.pets[pi].sep_at = now + 500.0;
            let ps = self.pets[pi].scale;
            let q = (0..self.pets.len()).find(|&x| {
                x != pi && self.pets[x].frame_cat.is_some() && !self.pets[x].roam.napping && self.dist(pi, x) < 40.0 * (ps + self.pets[x].scale)
            });
            if let Some(q) = q {
                let from = self.body(q);
                self.stroll_away(pi, from, now);
            }
        }
    }

    pub(crate) fn stroll_away(&mut self, pi: usize, from: (f64, f64), now: f64) {
        let h = self.pets[pi].frame_cat.as_ref().map_or(from, |c| c.hotspot);
        let (mut dx, mut dy) = (h.0 - from.0, h.1 - from.1);
        let hd = dx.hypot(dy);
        let d = if hd == 0.0 { 1.0 } else { hd };
        if d < 1.0 {
            dx = 1.0;
            dy = 0.0;
        }
        let s = self.pets[pi].scale;
        let x = clamp(h.0 + (dx / d) * 140.0 * s, 80.0, 80.0f64.max(self.w - 80.0));
        let y = clamp(h.1 + (dy / d) * 60.0 * s, 100.0, 100.0f64.max(self.h - 90.0));
        let ms = self.roam_to(pi, x, y, ROAM_WALK, now);
        self.pets[pi].roam.next_at = now + ms + 1500.0;
    }

    pub(crate) fn step_act(&mut self, a: &mut Act, now: f64) {
        match a.kind {
            Kind::Greet => self.step_greet(a, now),
            Kind::Play => self.step_play(a, now),
            Kind::Chase => self.step_chase(a, now),
            Kind::Pounce => self.step_pounce(a, now),
            Kind::Steal => self.step_steal(a, now),
            Kind::Nap => self.step_nap(a, now),
        }
    }

    pub(crate) fn step_greet(&mut self, a: &mut Act, now: f64) {
        if a.phase == "meet" {
            if !self.both_arrived(a) && now - a.t0 < 12000.0 {
                return;
            }
            a.phase = "hello";
            a.at = now;
            for &id in &a.cats {
                if let Some(i) = self.pidx(id) {
                    self.pets[i].drive = None;
                }
            }
            self.face_off(a);
            return;
        }
        let (l, r) = (self.pidx(a.cats[0]).expect("greet cat"), self.pidx(a.cats[1]).expect("greet cat"));
        let end = if a.nuzzle { 5.2 } else { 7.2 };
        for i in Self::due(a, now, &[0.8, 1.6, 2.7, end]) {
            match i {
                0 => self.trig(l, "meow"),
                1 => self.trig(r, "meow"),
                2 => {
                    if a.nuzzle {
                        self.trig(l, "nuzzle");
                        self.trig(r, "nuzzle");
                    } else {
                        self.trig(r, "groom");
                    }
                }
                _ => self.finish(a, now, None),
            }
        }
    }

    pub(crate) fn step_play(&mut self, a: &mut Act, now: f64) {
        if a.phase == "meet" {
            if !self.both_arrived(a) && now - a.t0 < 12000.0 {
                return;
            }
            a.phase = "fight";
            a.at = now;
            a.next = now + 800.0;
            for &id in &a.cats {
                if let Some(i) = self.pidx(id) {
                    self.pets[i].drive = None;
                }
            }
            self.face_off(a);
            return;
        }
        if now < a.next {
            return;
        }
        if a.swats > 0 {
            let i = self.pidx(a.cats[a.turn]).expect("play cat");
            self.swat(i);
            a.turn ^= 1;
            a.swats -= 1;
            a.next = now + self.rnd_in(450.0, 750.0);
            return;
        }
        let g = a.cats[if self.rnd() < 0.5 { 0 } else { 1 }];
        let gi = self.pidx(g).expect("play cat");
        self.pets[gi].cat.face(None);
        self.trig(gi, "groom");
        self.finish(a, now, Some((g, 4600.0)));
    }

    pub(crate) fn step_chase(&mut self, a: &mut Act, now: f64) {
        let (chaser, runner) = (self.pidx(a.chaser).expect("chaser"), self.pidx(a.runner).expect("runner"));
        if now < a.flee_at {
            self.pets[runner].drive = None;
        } else if self.pets[runner].drive.is_none() || self.arrived(runner) {
            let f = self.flee_point(runner, chaser);
            let sp = ROAM_TROT * self.pets[runner].scale * 0.9;
            self.drive(runner, f.0, f.1, sp);
        }
        if now < a.cool_until {
            self.pets[chaser].drive = None;
            return;
        }
        let r = self.body(runner);
        let sp = ROAM_TROT * self.pets[chaser].scale;
        self.drive(chaser, r.0, r.1, sp);
        if now - a.t0 > 15000.0 {
            return self.finish(a, now, None);
        }
        if self.dist(chaser, runner) > 55.0 * (self.pets[chaser].scale + self.pets[runner].scale) / 2.0 {
            return;
        }
        self.swat(chaser);
        a.swaps += 1;
        if a.swaps >= 3 {
            return self.finish(a, now, None);
        }
        std::mem::swap(&mut a.chaser, &mut a.runner);
        a.cool_until = now + 900.0;
        a.flee_at = now + 650.0;
        self.pets[chaser].drive = None;
        self.pets[runner].drive = None;
    }

    pub(crate) fn step_pounce(&mut self, a: &mut Act, now: f64) {
        let (p, q) = (self.pidx(a.cats[0]).expect("pouncer"), self.pidx(a.cats[1]).expect("target"));
        if a.phase == "approach" {
            if now - a.t0 > 15000.0 {
                return self.finish(a, now, None);
            }
            if !self.arrived(p) {
                return;
            }
            a.phase = "stalk";
            a.at = now;
            self.pets[p].drive = None;
            let bq = self.body(q);
            self.pets[p].cat.face(Some(bq));
            return;
        }
        if a.phase == "stalk" {
            for i in Self::due(a, now, &[0.5, 2.4]) {
                if i == 0 {
                    self.trig(p, "stalk");
                    if self.pets[q].state == "idle" || self.pets[q].state == "sit" {
                        self.trig(q, "groom");
                    }
                } else {
                    let (t, s) = (self.body(q), self.body(p));
                    let hd = (s.0 - t.0).hypot(s.1 - t.1);
                    let d = if hd == 0.0 { 1.0 } else { hd };
                    let ps = self.pets[p].scale;
                    a.land = (t.0 + (s.0 - t.0) / d * 35.0 * ps, t.1 + (s.1 - t.1) / d * 35.0 * ps);
                    self.pets[p].cat.face(None);
                    self.pets[p].cat.set_smoothness(1.0);
                    self.with_cat(p, |c| c.cancel());
                    let land = a.land;
                    self.with_cat(p, |c| c.pointer_move(land.0, land.1, now, true));
                    a.phase = "leap";
                    a.at = now;
                }
            }
            return;
        }
        if a.phase == "leap" {
            let s = self.body(p);
            let there = (s.0 - a.land.0).hypot(s.1 - a.land.1) < 70.0 * self.pets[p].scale;
            if a.landed.is_none() && (there || now - a.at > 700.0) {
                a.landed = Some(now);
                self.trig(p, "pawBoth");
                self.with_cat(q, |c| c.cancel());
                self.pets[q].cat.face(None);
            }
            if a.landed.is_some_and(|l| now - l > 600.0) {
                self.restore(p);
                let mut c = self.chase_of(self.pets[p].id, self.pets[q].id);
                c.uid = self.next_act_uid;
                self.next_act_uid += 1;
                c.t0 = now;
                if let Some(i) = self.acts.iter().position(|x| x.uid == a.uid) {
                    self.acts[i] = c;
                }
                a.dead = true;
            }
        }
    }

    pub(crate) fn step_steal(&mut self, a: &mut Act, now: f64) {
        let p = self.pidx(a.cats[0]).expect("thief");
        let o = self.pidx(a.owner).expect("owner");
        if a.phase == "go" {
            let owned = self.pets[o].roam.chasing_yarn && self.pets[o].roam.chase == Some(a.ball) && self.roaming(o);
            if !owned || now - a.t0 > 12000.0 {
                self.trig(p, "groom");
                let id = self.pets[p].id;
                return self.finish(a, now, Some((id, 4600.0)));
            }
            let Some(bi) = self.pidx(a.ball) else { return self.finish(a, now, None) };
            let c = self.pets[bi].yarn.center();
            let sp = ROAM_TROT * self.pets[p].scale * 1.15;
            self.drive(p, c.0, c.1, sp);
            let cur = self.pets[p].drive.expect("drive").cur;
            let near = (c.0 - cur.0).hypot(c.1 - cur.1) < 12.0 * self.pets[p].scale && self.pets[p].frame_cat.as_ref().is_some_and(|f| f.away < 36.0);
            if !near {
                return;
            }
            let side = if self.rnd() < 0.5 { Side::Left } else { Side::Right };
            self.with_cat(p, |k| k.press(side, cur.0, cur.1, now, true));
            self.pets[o].roam.chasing_yarn = false;
            self.pets[o].roam.goal = None;
            a.cats.push(self.pets[o].id);
            self.pets[o].drive = None;
            self.pets[p].drive = None;
            a.phase = "complain";
            a.at = now;
            return;
        }
        for i in Self::due(a, now, &[0.5, 1.0, 2.6]) {
            match i {
                0 => {
                    let b = self.body(p);
                    self.pets[o].cat.face(Some(b));
                }
                1 => self.trig(o, "meow"),
                _ => self.finish(a, now, None),
            }
        }
    }

    pub(crate) fn step_nap(&mut self, a: &mut Act, now: f64) {
        let p = self.pidx(a.cats[0]).expect("napper");
        let q = self.pidx(a.partner);
        let partner_ok = q.is_some_and(|q| self.mode_of(q) == Mode::Sleep || (self.roaming(q) && self.pets[q].roam.napping));
        if q.is_none() || !partner_ok || now - a.t0 > 15000.0 {
            return self.finish(a, now, None);
        }
        let q = q.expect("partner");
        if !self.arrived(p) {
            return;
        }
        if let Some(i) = self.acts.iter().position(|x| x.uid == a.uid) {
            self.acts.remove(i);
        }
        a.dead = true;
        self.pets[p].drive = None;
        self.pets[p].cat.face(None);
        self.trig(p, "lieDown");
        self.pets[p].roam.napping = true;
        self.pets[p].roam.goal = None;
        let theirs = if self.pets[q].roam.napping && self.mode_of(q) == Mode::Roam { self.pets[q].roam.next_at } else { now + 20000.0 };
        let extra = self.rnd_in(0.0, 6000.0);
        self.pets[p].roam.next_at = theirs.max(now + 15000.0) + extra;
        self.pets[p].social_at = now + self.rnd_in(15000.0, 25000.0);
    }
}
