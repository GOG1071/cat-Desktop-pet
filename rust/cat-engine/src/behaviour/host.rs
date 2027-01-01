//! The host bridge of `www/pet-app.js` (fast strings, config, actions, resize, yarn grab) as `impl World`.

use super::app::*;
use super::chan::{clamp, TAU};
use super::controller::Side;
use super::types::*;
use super::yarn::{ce, se};
use crate::world::{coat_known, World};
use serde_json::{json, Value};

fn num(parts: &[&str], i: usize) -> f64 {
    match parts.get(i) {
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

    pub(crate) fn show_toast(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.toast = Some(crate::contract::ToastView { text: text.to_string(), shown_ms: self.now_ms, hide_ms: None });
    }

    pub(crate) fn to_local(&self, px: f64, py: f64) -> (f64, f64) {
        let s = &self.screen;
        let (sw, sh) = (s.width.max(1.0), s.height.max(1.0));
        (clamp((px - s.left) / sw * self.w, 0.0, self.w), clamp((py - s.top) / sh * self.h, 0.0, self.h))
    }

    pub(crate) fn apply_offset(&self, lx: f64, ly: f64) -> (f64, f64) {
        if self.cfg.cursor_offset == 0.0 || self.pets[0].held_yarn.is_some() {
            return (lx, ly);
        }
        let ox = lx + self.cfg.cursor_offset * self.cfg.scale;
        let oy = ly + self.cfg.cursor_offset * 0.55 * self.cfg.scale;
        (clamp(ox, 16.0, self.w - 16.0), clamp(oy, 24.0, self.h - 16.0))
    }

    /// The host makes only the yarn balls clickable: every ball, [x, y, r] in CSS px (sent when moved).
    pub(crate) fn sync_yarn_hitbox(&mut self, force: bool) {
        let balls: Vec<[f64; 3]> = if self.cfg.visible && self.cfg.yarn_enabled {
            self.pets.iter().map(|q| {
                let o = q.yarn.center();
                [js_round(o.0), js_round(o.1), js_round(q.yarn.b.r + 12.0)]
            }).collect()
        } else {
            Vec::new()
        };
        let pickups: Vec<[f64; 3]> = if self.cfg.story.on && self.cfg.visible { self.story_pickup_boxes() } else { Vec::new() };
        let prev_p = &self.cfg.story.last_sent;
        let pickups_moved = prev_p.len() != pickups.len() || pickups.iter().zip(prev_p).any(|(b, p)| (0..3).any(|k| (b[k] - p[k]).abs() >= 2.0));
        let moved = force
            || pickups_moved
            || match &self.last_sent_balls {
                None => true,
                Some(prev) => prev.len() != balls.len() || balls.iter().zip(prev).any(|(b, p)| (0..3).any(|k| (b[k] - p[k]).abs() >= 2.0)),
            };
        if !moved {
            return;
        }
        self.last_sent_balls = Some(balls.clone());
        self.cfg.story.last_sent = pickups.clone();
        let first = balls.first().copied().unwrap_or([0.0; 3]);
        let mut msg = json!({ "t": "yarn", "x": first[0], "y": first[1], "r": first[2], "balls": balls, "cw": self.w, "ch": self.h });
        if self.cfg.story.on {
            msg["pickups"] = json!(pickups);
        }
        self.yarn_msg = Some(msg);
    }

    /// The yarn this cat carries follows its paws (or the cursor, while it trots over to fetch it).
    pub(crate) fn carry_held_yarn(&mut self, pi: usize, dt: f64) {
        let c = self.pets[pi].frame_cat.clone().expect("frame cat");
        let (px, py) = (self.pointer.x, self.pointer.y);
        let p = &mut self.pets[pi];
        let held = p.held_yarn.as_mut().expect("held");
        held.t += dt;
        let (ht, free) = (held.t, held.free_carry);
        let (b, bx0, bx1, bz0, bz1) = (p.yarn.b.clone(), p.yarn.x0, p.yarn.x1, p.yarn.z0, p.yarn.z1);
        if free {
            let tx = clamp(px, bx0, bx1);
            let ty = clamp(py + b.r * ce(), bz0 * se(), bz1 * se());
            let k = 1.0 - (-dt / 0.025).exp();
            p.yarn.carry(b.x + (tx - b.x) * k, b.z + (ty / se() - b.z) * k, dt);
        } else {
            let g = c.grip.map_or(0.0, |g| g.g);
            let hx = c.hotspot.0;
            let hy = c.hotspot.1 + b.r * ce();
            let k = (1.0 - (-dt / 0.035).exp()).max((ht / 0.3).min(1.0));
            let yaw = c.pose[super::chan::RYAW];
            let gx = c.grip.map_or(0.0, |g| g.x + yaw.sin() * b.r * 0.85);
            let gy = c.grip.map_or(0.0, |g| g.y + yaw.cos() * b.r * 0.85 * se());
            let tx = hx + (gx - hx) * g;
            let ty = hy + (gy - hy) * g;
            p.yarn.carry(b.x + (tx - b.x) * k, b.z + (ty / se() - b.z) * k, dt);
        }
    }

    pub(crate) fn center_on_spawn(&mut self) {
        if !self.bounds_known || !self.pets.iter().any(|p| p.spawn_pending) {
            return;
        }
        let dpr = self.dpr;
        let fits = |css: f64, px: f64| (css - px).abs() <= 4.0 || (css * dpr - px).abs() <= 4.0;
        if !fits(self.w, self.screen.width) || !fits(self.h, self.screen.height) {
            return;
        }
        for i in 0..self.pets.len() {
            if self.pets[i].spawn_pending {
                let at = self.spawn_spot(i);
                self.place_pet(i, at);
            }
        }
    }

    fn spawn_spot(&self, i: usize) -> (f64, f64) {
        if i == 0 {
            return (self.w * 0.5, self.h * 0.55);
        }
        let side = if i % 2 == 1 { 1.0 } else { -1.0 };
        let ring = ((i as f64) / 2.0).ceil();
        (
            clamp(self.w * 0.5 + side * ring * 280.0 * self.cfg.scale, 80.0, self.w - 80.0),
            clamp(self.h * 0.55 + (if (ring as i64) % 2 == 1 { 50.0 } else { -50.0 }) * self.cfg.scale, 100.0, self.h - 90.0),
        )
    }

    fn near_main(&mut self) -> (f64, f64) {
        let h = self.pets[0].frame_cat.as_ref().map_or((self.w * 0.5, self.h * 0.55), |c| c.hotspot);
        let ang = self.rnd() * TAU;
        let d = 300.0 * self.cfg.scale;
        (clamp(h.0 + ang.cos() * d, 80.0, self.w - 80.0), clamp(h.1 + ang.sin() * d * 0.6, 100.0, self.h - 90.0))
    }

    fn place_pet(&mut self, pi: usize, at: (f64, f64)) {
        let p = &mut self.pets[pi];
        p.spawn_pending = false;
        p.cat.warp(at.0, at.1);
        p.roam.target_x = at.0;
        p.roam.target_y = at.1;
        p.roam.goal = None;
        p.roam.cur = None;
        if p.held_yarn.is_none() {
            p.yarn.place_near(at.0, at.1);
        }
        p.last_cat_pos = None;
        self.sync_yarn_hitbox(true);
    }

    pub(crate) fn on_resize(&mut self, w: f64, h: f64, scale: f64) {
        self.w = w.max(1.0);
        self.h = h.max(1.0);
        self.dpr = if scale > 0.0 { scale } else { 1.0 };
        let (w, h) = (self.w, self.h);
        for p in self.pets.iter_mut() {
            p.cat.set_bounds(w, h);
            let s = p.scale;
            p.yarn.bounds(0.0, w, 32.0, h - 48.0, s, false);
            p.last_cat_pos = None;
        }
        self.center_on_spawn();
    }

    fn sync_extra_pets(&mut self, list: &[Value]) {
        let story = self.cfg.story.on;
        // (coat key or base, mode, scale, spec, speed)
        type Want<'a> = (String, Option<&'a str>, Option<f64>, Option<&'a Value>, Option<f64>);
        let want: Vec<Want> = list
            .iter()
            .filter_map(|c| match c {
                Value::String(s) => Some((s.clone(), None, None, None, None)),
                Value::Object(o) => o.get("coat").and_then(|v| v.as_str()).map(|s| {
                    let spec = if story { o.get("spec").filter(|v| v.is_object()) } else { None };
                    (s.to_string(), o.get("mode").and_then(|v| v.as_str()), o.get("scale").and_then(|v| v.as_f64()), spec, o.get("speed").and_then(|v| v.as_f64()))
                }),
                _ if story => Some((String::new(), None, None, None, None)), // keep the slot: the default coat is drawn
                _ => None,
            })
            .filter(|c| story || coat_known(&c.0))
            .collect();
        // Story: the index is the identity, so an entry is never dropped; a coat key (spec or base) is resolved here.
        let mut warns: Vec<String> = Vec::new();
        let mut keys: Vec<String> = Vec::new();
        for w in want.iter() {
            if !story {
                keys.push(w.0.clone());
                continue;
            }
            let (k, warn) = self.story_coat(&w.0, w.3);
            keys.push(k.clone());
            if let Some(m) = warn {
                warns.push(m);
            }
        }
        while self.pets.len() - 1 > want.len() {
            self.pets.pop();
        }
        for (i, (_, mode, scale, _, speed)) in want.iter().enumerate() {
            let coat = &keys[i];
            let mode = if *mode == Some("sleep") { Mode::Sleep } else { Mode::Roam };
            let scale = match scale { Some(s) if *s > 0.2 => *s, _ => self.cfg.scale };
            if i + 1 >= self.pets.len() {
                let mut n = self.make_pet(coat, Some(mode), scale);
                if story {
                    n.speed = speed.map_or(1.0, |s| clamp(s, 0.1, 2.0));
                }
                self.pets.push(n);
                if !self.pets[0].spawn_pending {
                    let at = self.near_main();
                    let ni = self.pets.len() - 1;
                    self.place_pet(ni, at);
                }
                continue;
            }
            let pi = i + 1;
            if story {
                self.pets[pi].speed = speed.map_or(1.0, |s| clamp(s, 0.1, 2.0));
            }
            self.pets[pi].coat = coat.clone();
            if (self.pets[pi].scale - scale).abs() > 1e-3 {
                let (w, h) = (self.w, self.h);
                let p = &mut self.pets[pi];
                p.scale = scale;
                p.cat.set_scale(scale);
                p.yarn.bounds(0.0, w, 32.0, h - 48.0, scale, false);
            }
            if self.pets[pi].mode != mode {
                let prev = self.pets[pi].mode;
                self.pets[pi].mode = mode;
                self.apply_mode_to(pi, Some(prev));
            }
        }
        for m in warns {
            self.story_log(m);
        }
        self.sync_yarn_hitbox(true);
    }

    pub(crate) fn apply_config(&mut self, next: &Value, silent: bool) {
        if !next.is_object() {
            return;
        }
        let (w, h) = (self.w, self.h);
        if let Some(on) = next.get("story").and_then(|v| v.as_bool()) {
            if on {
                self.cfg.story.on = true;
            } else if self.cfg.story.on {
                self.story_off();
            }
        }
        if let Some(c) = next.get("coat").and_then(|v| v.as_str()) {
            if coat_known(c) {
                self.cfg.coat = c.to_string();
                self.pets[0].coat = c.to_string();
            }
        }
        if self.cfg.story.on {
            if let Some(spec) = next.get("coatSpec").filter(|v| v.is_object()) {
                let base = spec.get("base").and_then(|v| v.as_str()).unwrap_or("");
                let (key, warn) = self.story_coat(base, Some(spec));
                self.pets[0].coat = key;
                if let Some(m) = warn {
                    self.story_log(m);
                }
            }
            if let Some(s) = next.get("speed").and_then(|v| v.as_f64()) {
                self.pets[0].speed = clamp(s, 0.1, 2.0);
            }
        }
        if let Some(s) = next.get("scale").and_then(|v| v.as_f64()).filter(|s| *s > 0.2) {
            self.cfg.scale = s;
            let p = &mut self.pets[0];
            p.scale = s;
            p.cat.set_scale(s);
            p.yarn.bounds(0.0, w, 32.0, h - 48.0, s, false);
        }
        if let Some(b) = next.get("sound").and_then(|v| v.as_bool()) {
            self.cfg.sound = b;
            self.sync_voice();
            if b { self.sound.init() } else { self.sound.hush() }
        }
        if let Some(v) = next.get("soundVolume").and_then(|v| v.as_f64()) {
            self.cfg.sound_volume = clamp(v, 0.0, 1.0);
        }
        if let Some(b) = next.get("yarnEnabled").and_then(|v| v.as_bool()) {
            let was = self.cfg.yarn_enabled;
            self.cfg.yarn_enabled = b;
            for pi in 0..self.pets.len() {
                let s = self.pets[pi].scale;
                if !was && b {
                    self.pets[pi].yarn.bounds(0.0, w, 32.0, h - 48.0, s, true);
                }
                if !b {
                    self.end_yarn_demo(pi);
                    if self.pets[pi].held_yarn.is_some() {
                        self.pets[pi].held_yarn = None;
                        self.with_cat(pi, |c| c.drop_grip());
                    }
                }
            }
        }
        if let Some(l) = next.get("extraCats").and_then(|v| v.as_array()) {
            self.sync_extra_pets(l);
        }
        if let Some(m) = next.get("mode").and_then(|v| v.as_str()) {
            let m = match m { "follow" => Some(Mode::Follow), "roam" => Some(Mode::Roam), "sleep" => Some(Mode::Sleep), _ => None };
            if let Some(m) = m.filter(|m| *m != self.cfg.mode) {
                let prev = self.cfg.mode;
                self.cfg.mode = m;
                if let Some(d) = self.left_drag.take() {
                    if d.active {
                        self.with_cat(0, |c| c.drop_grip());
                    }
                }
                self.apply_mode_to(0, Some(prev));
            }
        }
        let flag = |k: &str| next.get(k).and_then(|v| v.as_bool());
        if let Some(b) = flag("reactClicks") { self.cfg.react_clicks = b; }
        if let Some(b) = flag("reactScroll") { self.cfg.react_scroll = b; }
        if let Some(b) = flag("reactShake") { self.cfg.react_shake = b; }
        if let Some(b) = flag("clickRipples") { self.cfg.click_ripples = b; }
        if let Some(b) = flag("showOutline") { self.cfg.show_outline = b; }
        if let Some(b) = flag("showShadow") { self.cfg.show_shadow = b; }
        if let Some(b) = flag("showBones") { self.cfg.show_bones = b; }
        if let Some(f) = next.get("maxFps").and_then(|v| v.as_f64()).filter(|f| *f >= 0.0) {
            self.cfg.max_fps = f;
        }
        if let Some(b) = flag("visible") {
            self.cfg.visible = b;
            if !b {
                if let Some(d) = self.left_drag.take() {
                    if d.active {
                        self.with_cat(0, |c| c.drop_grip());
                    }
                }
            }
        }
        if let Some(o) = next.get("cursorOffset").and_then(|v| v.as_f64()) {
            self.cfg.cursor_offset = clamp(o, 0.0, 80.0);
        }
        if !silent {
            if let Some(t) = next.get("toast").and_then(|v| v.as_str()) {
                self.show_toast(t);
            }
        }
    }

    pub(crate) fn handle_action(&mut self, action: &str, payload: &Value) {
        self.sound.init();
        match action {
            "meow" => {
                let loud = payload.get("loud").and_then(|v| v.as_f64()).unwrap_or(1.0);
                self.cat_meow(0, loud);
            }
            "purr" => self.cat_trigger(0, "purr360", None),
            "spinFall" => self.cat_trigger(0, "spinFall", None),
            "stretch" => self.cat_trigger(0, "stretch", None),
            "roll" => self.cat_trigger(0, "roll", None),
            "sleep" => self.cat_trigger(0, "lieDown", None),
            "pawBoth" => self.cat_trigger(0, "pawBoth", None),
            "loading" => {
                let l = if self.pets[0].load_left > 0.0 { 0.0 } else { 5.0 };
                self.pets[0].load_left = l;
                self.with_cat(0, |c| c.set_loading(l > 0.0));
                self.show_toast(if l > 0.0 { "Loading..." } else { "Done loading!" });
            }
            "tossYarn" => {
                self.cfg.yarn_enabled = true;
                let (w, h, s) = (self.w, self.h, self.pets[0].scale);
                self.pets[0].yarn.bounds(0.0, w, 32.0, h - 48.0, s, false);
                let (px, py) = (self.pointer.x, self.pointer.y);
                {
                    let mut r = self.rng.lock().expect("rng");
                    self.pets[0].yarn.toss(px, py, &mut r);
                }
                self.show_toast("New yarn ball!");
            }
            "demoYarn" => {
                self.start_yarn_demo(0);
                self.show_toast("The cat is hugging the yarn!");
            }
            "storyItem" => self.story_item(payload),
            "storyClear" => self.story_clear(),
            "toast" => {
                if let Some(t) = payload.get("text").and_then(|v| v.as_str()) {
                    self.show_toast(t);
                }
            }
            _ => {}
        }
    }

    fn grab_yarn(&mut self, qi: usize, p: (f64, f64), now: f64) {
        self.end_yarn_demo(qi);
        if self.cat_is_far(qi, p.0, p.1) {
            self.pets[qi].held_yarn = Some(Held { t: 0.0, is_demo: false, free_carry: true, fetching: true, t0: Some(now), x0: p.0, y0: p.1 });
            self.start_fetch(qi, Then::Grab);
            self.story_act("drag", &[qi]);
            return;
        }
        self.with_cat(qi, |c| c.cancel());
        self.with_cat(qi, |c| c.pointer_move(p.0, p.1, now, true));
        let (r, s) = (self.pets[qi].yarn.b.r, self.pets[qi].scale);
        let grabbed = self.with_cat(qi, |c| c.grab((r * 1.45) / s, r * ce(), None, None));
        self.pets[qi].held_yarn = Some(Held { t: 0.0, is_demo: false, free_carry: !grabbed, fetching: false, t0: Some(now), x0: p.0, y0: p.1 });
        self.story_act("drag", &[qi]);
    }

    fn release_yarn(&mut self, qi: usize, now: f64) {
        let held = self.pets[qi].held_yarn.expect("held");
        let was_fetching = held.fetching;
        if was_fetching {
            if let Some(f) = self.pets[qi].fetch.as_mut() {
                f.then = Then::None;
            }
        }
        let was_cat_grab = !held.free_carry;
        let (px, py) = (self.pointer.x, self.pointer.y);
        let quick = held.t0.is_some_and(|t0| now - t0 < 230.0) && (px - held.x0).hypot(py - held.y0) < 8.0;
        self.pets[qi].held_yarn = None;
        if was_cat_grab {
            self.with_cat(qi, |c| c.drop_grip());
        }
        if quick {
            let o = self.pets[qi].yarn.center();
            let (mut dx, mut dy) = (o.0 - px, o.1 - py);
            let len = dx.hypot(dy);
            if len < 3.0 {
                let ang = self.rnd() * TAU;
                dx = ang.cos();
                dy = ang.sin();
            } else {
                dx /= len;
                dy /= len;
            }
            let speed = 560.0 + self.rnd() * 160.0;
            let y = &mut self.pets[qi].yarn;
            y.b.vx = 0.0;
            y.b.vz = 0.0;
            y.push(dx * speed, (dy * speed) / se(), 260.0);
            if was_fetching && self.pets[qi].fetch.is_some() {
                self.pets[qi].fetch.as_mut().expect("fetch").then = Then::Swat;
            } else if self.mode_of(qi) != Mode::Sleep {
                self.with_cat(qi, |c| c.press(Side::Left, px, py, now, true));
            }
            self.sound.init();
        } else {
            let b = &mut self.pets[qi].yarn.b;
            let v = b.vx.hypot(b.vz);
            let k = if v < 60.0 { 0.0 } else { (1100.0 / v).min(1.0) };
            b.vx *= k;
            b.vz *= k;
        }
    }

    pub(crate) fn on_fast_message(&mut self, s: &str, now: f64) {
        let Some(ty) = s.chars().next() else { return };
        let rest = if s.len() >= 2 { &s[2..] } else { "" };
        let parts: Vec<&str> = rest.split(',').collect();
        match ty {
            'm' => self.fast_move(&parts, now),
            'd' => self.fast_down(&parts, now),
            'u' => {
                if num(&parts, 0) == 0.0 {
                    if let Some(d) = self.left_drag.take() {
                        if d.active {
                            self.with_cat(0, |c| c.drop_grip());
                        }
                    }
                    if let Some(h) = self.user_holder() {
                        self.release_yarn(h, now);
                    }
                }
            }
            'w' => {
                // Only a cat in follow mode reacts to the wheel; roam and sleep ignore it.
                if !self.cfg.visible || !self.cfg.react_scroll || self.cfg.mode != Mode::Follow {
                    return;
                }
                let (dx, dy) = (num(&parts, 0), num(&parts, 1));
                self.with_cat(0, |c| c.scroll(dx, dy, now));
            }
            'v' => {
                if !self.cfg.visible {
                    return;
                }
                self.sound.init();
                let loud = num(&parts, 0);
                for pi in 0..self.pets.len() {
                    self.cat_meow(pi, loud);
                }
            }
            'b' => {
                self.screen = ScreenMap { left: num(&parts, 0), top: num(&parts, 1), width: num(&parts, 2).max(1.0), height: num(&parts, 3).max(1.0) };
                self.bounds_known = true;
                self.center_on_spawn();
                self.sync_yarn_hitbox(true);
            }
            _ => {}
        }
    }

    fn fast_move(&mut self, parts: &[&str], now: f64) {
        let (gx, gy) = (num(parts, 0), num(parts, 1));
        let p = self.to_local(gx, gy);
        self.pointer.x = p.0;
        self.pointer.y = p.1;
        let s = self.screen;
        let on_screen = gx >= s.left && gy >= s.top && gx < s.left + s.width && gy < s.top + s.height;
        if !self.pointer.seen && self.pets[0].held_yarn.is_none() && self.pets[0].demo.is_none() && on_screen {
            self.pets[0].yarn.place_near(p.0, p.1);
            self.sync_yarn_hitbox(true);
        }
        self.pointer.seen = true;
        if !self.cfg.visible {
            return;
        }
        if let Some(h) = self.user_holder() {
            if !self.pets[h].held_yarn.is_some_and(|x| x.fetching) {
                self.with_cat(h, |c| c.pointer_move(p.0, p.1, now, true));
            }
            return;
        }
        if self.pets[0].fetch.is_some() {
            return;
        }
        if self.cfg.mode == Mode::Follow && self.pets[0].demo.is_none() {
            if let Some(mut d) = self.left_drag {
                if self.cfg.react_clicks {
                    if !d.active && (p.0 - d.x0).hypot(p.1 - d.y0) > 10.0 {
                        d.active = true;
                        self.left_drag = Some(d);
                        self.with_cat(0, |c| c.grab(18.0, 0.0, None, None));
                        self.story_act("drag", &[0]);
                    }
                    if d.active {
                        self.pets[0].follow_dest = Some(p);
                        self.feel_if_near(0, p.0, p.1, now);
                        return;
                    }
                }
            }
            let dest = self.apply_offset(p.0, p.1);
            self.pets[0].follow_dest = Some(dest);
            self.feel_if_near(0, dest.0, dest.1, now);
        }
    }

    fn fast_down(&mut self, parts: &[&str], now: f64) {
        let btn = num(parts, 0);
        let p = self.to_local(num(parts, 1), num(parts, 2));
        let n = num(parts, 3);
        let flag = if n.is_nan() || n == 0.0 { 0.0 } else { n };
        self.pointer.x = p.0;
        self.pointer.y = p.1;
        if !self.cfg.visible {
            return;
        }
        self.sound.init();
        // Story: a pickup under the press is taken first, yarn on or off, and no cat sees the press.
        if (btn == 0.0 || btn == 1.0) && self.story_click(p.0, p.1) {
            return;
        }
        if btn == 0.0 && self.cfg.yarn_enabled && (flag == 2.0 || flag == 1.0) {
            if let Some(q) = self.yarn_at(p.0, p.1, flag == 2.0) {
                self.left_drag = None;
                self.grab_yarn(q, p, now);
                return;
            }
        }
        if btn == 1.0 && self.cfg.yarn_enabled && flag == 2.0 {
            let Some(q) = self.yarn_at(p.0, p.1, true) else { return };
            self.story_act("poke", &[q]);
            self.end_yarn_demo(q);
            let ang = self.rnd() * TAU;
            self.pets[q].yarn.push(ang.cos() * 520.0, ang.sin() * 520.0, 240.0);
            if self.mode_of(q) == Mode::Sleep {
                return;
            }
            if self.cat_is_far(q, p.0, p.1) {
                self.start_fetch(q, Then::Swat);
                return;
            }
            self.with_cat(q, |c| c.cancel());
            self.with_cat(q, |c| c.pointer_move(p.0, p.1, now, true));
            self.with_cat(q, |c| c.press(Side::Right, p.0, p.1, now, true));
            return;
        }
        if !self.cfg.react_clicks || self.cfg.mode == Mode::Sleep {
            return;
        }
        if self.cfg.mode == Mode::Follow {
            if btn == 0.0 {
                self.left_drag = Some(LeftDrag { x0: p.0, y0: p.1, active: false });
            }
            self.story_act("poke", &[0]);
            let dest = self.apply_offset(p.0, p.1);
            self.pets[0].follow_dest = Some(dest);
            let at = self.pets[0].follow_cur.unwrap_or(dest);
            let side = if btn == 1.0 { Side::Right } else if btn == 2.0 { Side::Both } else { Side::Left };
            self.with_cat(0, |c| c.press(side, at.0, at.1, now, false));
        }
    }
}
