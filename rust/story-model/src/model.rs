//! The Story rules: needs, pickups, shop, interactions, breeding. Pure and seeded; the caller passes `now_unix_ms`.
//! Every number is in `balance.rs`.

use crate::balance::*;
use crate::coatmix;
use crate::rng::Rng;
use crate::*;

fn clamp_need(v: f32) -> f32 {
    v.clamp(0.0, NEED_MAX)
}

/// Chance that an awake cat at this happiness (0..=100) catches a spawned pickup.
pub fn catch_chance(happiness: f32) -> f64 {
    CATCH_BASE + CATCH_PER_HAPPY * f64::from(happiness).clamp(0.0, 100.0) / 100.0
}

/// Chance per 600 s check that a breeding attempt happens, from the pair's average happiness.
pub fn breed_event_chance(avg_happiness: f32) -> f64 {
    BREED_EVENT_MIN + BREED_EVENT_SPAN * ((f64::from(avg_happiness) - BREED_HAPPY_FLOOR) / BREED_HAPPY_RANGE).clamp(0.0, 1.0)
}

/// Chance that an attempt makes a kitten, from the global pity counter.
pub fn pity_chance(pity: u32) -> f64 {
    (PITY_STEP * f64::from(pity + 1)).min(1.0)
}

fn log(msg: &str) {
    eprintln!("[story] {msg}");
}

impl StoryCat {
    /// Asleep by the model or by the user's mode.
    pub fn effective_sleep(&self) -> bool {
        self.asleep || self.user_mode == "sleep"
    }
    pub fn age_ms(&self, now_unix_ms: i64) -> i64 {
        (now_unix_ms - self.born_unix_ms).max(0)
    }
    pub fn is_adult(&self, now_unix_ms: i64) -> bool {
        self.age_ms(now_unix_ms) >= ADULT_AGE_MS
    }
    /// 0.55 at birth, linear to 1.0 at 24 h of age.
    pub fn scale_factor(&self, now_unix_ms: i64) -> f64 {
        let grown = (self.age_ms(now_unix_ms) as f64 / ADULT_AGE_MS as f64).clamp(0.0, 1.0);
        KITTEN_SCALE_BIRTH + (KITTEN_SCALE_ADULT - KITTEN_SCALE_BIRTH) * grown
    }
    /// Food or water at 0.
    pub fn is_starving(&self) -> bool {
        self.needs.food <= 0.0 || self.needs.water <= 0.0
    }
    /// Movement multiplier for the engine.
    pub fn speed(&self) -> f64 {
        if self.is_starving() {
            SPEED_STARVING
        } else {
            SPEED_NORMAL
        }
    }
    pub(crate) fn breed_eligible(&self, now_unix_ms: i64) -> bool {
        self.is_adult(now_unix_ms)
            && !self.effective_sleep()
            && self.needs.food >= BREED_MIN_FOOD
            && self.needs.water >= BREED_MIN_WATER
            && self.needs.sleep >= BREED_MIN_SLEEP
            && self.needs.happiness >= BREED_MIN_HAPPY
    }
    /// Label for toasts (DD4): "Cat N" or "Kitten N".
    fn label(&self, index: usize, now_unix_ms: i64) -> String {
        let kind = if self.is_adult(now_unix_ms) { "Cat" } else { "Kitten" };
        format!("{kind} {}", index + 1)
    }
    fn new_starting(sex: Sex, spec: CoatSpec, type_id: String, colour: ColourRef, born_unix_ms: i64, starter: bool, index: usize, now_unix_ms: i64) -> StoryCat {
        StoryCat {
            sex,
            type_id,
            colour,
            spec,
            needs: Needs { food: STARTER_FOOD, water: STARTER_WATER, sleep: STARTER_SLEEP, happiness: STARTER_HAPPINESS },
            asleep: false,
            user_mode: if index == 0 { "follow" } else { "roam" }.to_string(),
            born_unix_ms,
            starter,
            last_interaction_ms: now_unix_ms - INTERACTION_COOLDOWN_MS,
            wake_grace_until_ms: 0,
        }
    }
}

/// Moves `dt_h` hours of needs for one cat at the awake or asleep rates; returns nothing, clamps at 0..=100.
fn drain(cat: &mut StoryCat, dt_h: f32, asleep: bool) {
    let (food, water, sleep) = if asleep {
        (-FOOD_DRAIN_ASLEEP_PER_H, -WATER_DRAIN_ASLEEP_PER_H, SLEEP_GAIN_ASLEEP_PER_H)
    } else {
        (-FOOD_DRAIN_AWAKE_PER_H, -WATER_DRAIN_AWAKE_PER_H, -SLEEP_DRAIN_AWAKE_PER_H)
    };
    let n = &mut cat.needs;
    n.food = clamp_need(n.food + food * dt_h);
    n.water = clamp_need(n.water + water * dt_h);
    n.sleep = clamp_need(n.sleep + sleep * dt_h);
    let starving = n.food <= 0.0 || n.water <= 0.0;
    let (target, rate) = if starving {
        (0.0, HAPPY_DRIFT_STARVING_PER_H)
    } else {
        (TARGET_W_FOOD * n.food + TARGET_W_WATER * n.water + TARGET_W_SLEEP * n.sleep, HAPPY_DRIFT_PER_H)
    };
    let max_move = rate * dt_h;
    n.happiness = clamp_need(n.happiness + (target - n.happiness).clamp(-max_move, max_move));
}

/// A need crossed `LOW_NEED_TOAST_AT` downward between `before` and `after`.
fn low_need_toasts(label: &str, before: &Needs, after: &Needs, out: &mut Vec<StoryOut>) {
    let crossed = |b: f32, a: f32| b >= LOW_NEED_TOAST_AT && a < LOW_NEED_TOAST_AT;
    if crossed(before.food, after.food) {
        out.push(StoryOut::Toast(format!("{label} is hungry")));
    }
    if crossed(before.water, after.water) {
        out.push(StoryOut::Toast(format!("{label} is thirsty")));
    }
    if crossed(before.sleep, after.sleep) {
        out.push(StoryOut::Toast(format!("{label} is sleepy")));
    }
}

fn push_once(out: &mut Vec<StoryOut>, item: StoryOut) {
    if !out.contains(&item) {
        out.push(item);
    }
}

fn scale_bucket(factor: f64) -> i64 {
    (factor / KITTEN_SCALE_PUSH_STEP + 1e-9).floor() as i64
}

impl Story {
    /// 60 cash, 2 gems, pity 0, no cats until `onboard`.
    pub fn new(seed: u64, now_unix_ms: i64) -> Story {
        let mut rng = Rng::new(seed);
        let delay = Story::next_pickup_delay_ms(&mut rng);
        Story {
            version: 1,
            cats: Vec::new(),
            cash: START_CASH,
            gems: START_GEMS,
            pity: 0,
            rng_state: rng.state(),
            saved_unix_ms: now_unix_ms,
            next_pickup_ms: now_unix_ms + delay,
            next_breed_check_ms: now_unix_ms + BREED_CHECK_EVERY_MS,
            next_pickup_id: 1,
            live: Vec::new(),
        }
    }

    pub fn parts() -> Parts {
        serde_json::from_str(PARTS_JSON).expect("story-parts.json is embedded and valid")
    }

    fn next_pickup_delay_ms(rng: &mut Rng) -> i64 {
        (rng.range(PICKUP_DELAY_MIN_S, PICKUP_DELAY_MAX_S) * 1000.0) as i64
    }

    /// Applies the offline catch-up (asleep rates, capped) for the time since `saved_unix_ms`. No pickups, no breeding.
    pub fn resume(&mut self, now_unix_ms: i64) -> Vec<StoryOut> {
        let away_ms = (now_unix_ms - self.saved_unix_ms).max(0) as f64;
        let dt_h = (away_ms / MS_PER_H).min(OFFLINE_CAP_H) as f32;
        for cat in &mut self.cats {
            drain(cat, dt_h, true);
        }
        self.saved_unix_ms = now_unix_ms;
        self.live.clear();
        self.next_pickup_ms = self.next_pickup_ms.max(now_unix_ms + (PICKUP_DELAY_MIN_S * 1000.0) as i64);
        self.next_breed_check_ms = self.next_breed_check_ms.max(now_unix_ms + BREED_CHECK_EVERY_MS);
        vec![StoryOut::PushConfig]
    }

    pub fn step(&mut self, dt_s: f64, now_unix_ms: i64) -> Vec<StoryOut> {
        let mut out = Vec::new();
        self.saved_unix_ms = now_unix_ms;
        if self.cats.is_empty() || dt_s <= 0.0 {
            return out;
        }
        let dt_h = (dt_s / 3600.0) as f32;
        let prev_ms = now_unix_ms - (dt_s * 1000.0) as i64;
        for (i, cat) in self.cats.iter_mut().enumerate() {
            let (before, was_starving, was_bucket) = (cat.needs, cat.is_starving(), scale_bucket(cat.scale_factor(prev_ms)));
            let asleep_now = cat.effective_sleep();
            drain(cat, dt_h, asleep_now);
            if cat.asleep && cat.needs.sleep >= NEED_MAX {
                cat.asleep = false;
                push_once(&mut out, StoryOut::PushConfig);
            } else if !cat.effective_sleep() && cat.needs.sleep <= 0.0 && now_unix_ms >= cat.wake_grace_until_ms {
                cat.asleep = true;
                push_once(&mut out, StoryOut::PushConfig);
            }
            if cat.is_starving() != was_starving || scale_bucket(cat.scale_factor(now_unix_ms)) != was_bucket {
                push_once(&mut out, StoryOut::PushConfig);
            }
            low_need_toasts(&cat.label(i, now_unix_ms), &before, &cat.needs, &mut out);
        }
        self.expire_stale_pickups(now_unix_ms);
        let mut rng = Rng::new(u64::from(self.rng_state));
        if now_unix_ms >= self.next_pickup_ms {
            self.next_pickup_ms = now_unix_ms + Story::next_pickup_delay_ms(&mut rng);
            if self.live.len() < PICKUP_MAX_LIVE {
                out.push(self.spawn_pickup(&mut rng, now_unix_ms));
            }
        }
        if now_unix_ms >= self.next_breed_check_ms {
            self.next_breed_check_ms = now_unix_ms + BREED_CHECK_EVERY_MS;
            self.breed_check(&mut rng, now_unix_ms, &mut out);
        }
        self.rng_state = rng.state();
        out
    }

    fn expire_stale_pickups(&mut self, now_unix_ms: i64) {
        self.live.retain(|p| {
            let keep = now_unix_ms - p.spawned_ms <= PICKUP_TIMEOUT_MS;
            if !keep {
                log(&format!("pickup {} dropped after {} ms with no event", p.id, PICKUP_TIMEOUT_MS));
            }
            keep
        });
    }

    fn spawn_pickup(&mut self, rng: &mut Rng, now_unix_ms: i64) -> StoryOut {
        let id = self.next_pickup_id;
        self.next_pickup_id += 1;
        let (kind, value) = if rng.next() < PICKUP_CASH_CHANCE {
            (Currency::Cash, rng.range(f64::from(PICKUP_CASH_MIN), f64::from(PICKUP_CASH_MAX) + 1.0) as u32)
        } else {
            (Currency::Gem, rng.range(f64::from(PICKUP_GEM_MIN), f64::from(PICKUP_GEM_MAX) + 1.0) as u32)
        };
        let x = rng.range(PICKUP_X_MIN, PICKUP_X_MAX) as f32;
        let mut catcher = None;
        for (i, cat) in self.cats.iter().enumerate() {
            if !cat.effective_sleep() && rng.next() < catch_chance(cat.needs.happiness) {
                catcher = Some(i);
                break;
            }
        }
        let pickup = Pickup { id, kind, value, catcher, spawned_ms: now_unix_ms };
        self.live.push(pickup.clone());
        StoryOut::SpawnPickup(pickup, x)
    }

    pub fn on_event(&mut self, ev: &StoryEvent, now_unix_ms: i64) -> Vec<StoryOut> {
        match ev {
            StoryEvent::Pickup { id, outcome } => self.on_pickup(*id, outcome),
            StoryEvent::Act { kind, cats } => self.on_act(kind, cats, now_unix_ms),
        }
    }

    /// Each pickup id is settled once: a caught one credits, an expired one only leaves the live list.
    fn on_pickup(&mut self, id: u32, outcome: &PickupOutcome) -> Vec<StoryOut> {
        let Some(pos) = self.live.iter().position(|p| p.id == id) else {
            log(&format!("ignored event for unknown or settled pickup {id}"));
            return Vec::new();
        };
        let pickup = self.live.remove(pos);
        if let PickupOutcome::CaughtByCat(i) = outcome {
            if *i >= self.cats.len() {
                log(&format!("pickup {id} caught by unknown cat {i}; credited anyway"));
            }
        }
        if matches!(outcome, PickupOutcome::Expired) {
            return Vec::new();
        }
        match pickup.kind {
            Currency::Cash => self.cash += u64::from(pickup.value),
            Currency::Gem => self.gems += u64::from(pickup.value),
        }
        vec![StoryOut::Save]
    }

    fn on_act(&mut self, kind: &str, cats: &[usize], now_unix_ms: i64) -> Vec<StoryOut> {
        // (food, water, sleep cost, happiness gain)
        let (food, water, sleep, gain) = match kind {
            "greet" | "play" | "chase" | "pounce" | "steal" => (ACT_COST_FOOD, ACT_COST_WATER, ACT_COST_SLEEP, ACT_GAIN_HAPPY),
            "nap" => (0.0, 0.0, 0.0, NAP_GAIN_HAPPY),
            "drag" | "poke" => (USER_COST_FOOD, USER_COST_WATER, USER_COST_SLEEP, USER_GAIN_HAPPY),
            other => {
                log(&format!("ignored unknown act kind '{other}'"));
                return Vec::new();
            }
        };
        let mut out = Vec::new();
        for &i in cats {
            let Some(cat) = self.cats.get_mut(i) else {
                log(&format!("ignored act for unknown cat {i}"));
                continue;
            };
            if now_unix_ms - cat.last_interaction_ms < INTERACTION_COOLDOWN_MS {
                continue;
            }
            cat.last_interaction_ms = now_unix_ms;
            let (before, was_starving) = (cat.needs, cat.is_starving());
            let n = &mut cat.needs;
            n.food = clamp_need(n.food - food);
            n.water = clamp_need(n.water - water);
            n.sleep = clamp_need(n.sleep - sleep);
            n.happiness = clamp_need(n.happiness + gain);
            if cat.is_starving() != was_starving {
                push_once(&mut out, StoryOut::PushConfig);
            }
            low_need_toasts(&cat.label(i, now_unix_ms), &before, &cat.needs, &mut out);
        }
        out
    }

    /// Checks the total price (price x cats fed) first; no partial purchase.
    pub fn buy_and_feed(&mut self, target: ShopTarget, item: ShopItem) -> Result<Vec<StoryOut>, ShopError> {
        let fed: Vec<usize> = match target {
            ShopTarget::Cat(i) if i < self.cats.len() => vec![i],
            ShopTarget::Cat(_) => return Err(ShopError::NoSuchCat),
            ShopTarget::All if self.cats.is_empty() => return Err(ShopError::NoSuchCat),
            ShopTarget::All => (0..self.cats.len()).collect(),
        };
        let count = fed.len() as u64;
        match item {
            ShopItem::Food | ShopItem::Water => {
                let total = count * if item == ShopItem::Food { FOOD_PRICE_CASH } else { WATER_PRICE_CASH };
                if self.cash < total {
                    return Err(ShopError::NotEnough);
                }
                self.cash -= total;
            }
            ShopItem::Treat => {
                let total = count * TREAT_PRICE_GEMS;
                if self.gems < total {
                    return Err(ShopError::NotEnough);
                }
                self.gems -= total;
            }
        }
        let mut out = vec![StoryOut::Save];
        for i in fed {
            let cat = &mut self.cats[i];
            let was_starving = cat.is_starving();
            let n = &mut cat.needs;
            match item {
                ShopItem::Food => n.food = clamp_need(n.food + FOOD_GAIN),
                ShopItem::Water => n.water = clamp_need(n.water + WATER_GAIN),
                ShopItem::Treat => {
                    n.food = NEED_MAX;
                    n.water = NEED_MAX;
                    n.happiness = clamp_need(n.happiness + TREAT_HAPPY_GAIN);
                }
            }
            if cat.is_starving() != was_starving {
                push_once(&mut out, StoryOut::PushConfig);
            }
        }
        Ok(out)
    }

    /// Exactly one Male and one Female, types and colours from `parts()`; works once.
    pub fn onboard(&mut self, picks: &[StarterPick], now_unix_ms: i64) -> Result<Vec<StoryOut>, String> {
        if !self.cats.is_empty() {
            return Err("already onboarded; reset to pick again".to_string());
        }
        let males = picks.iter().filter(|p| p.sex == Sex::Male).count();
        let females = picks.iter().filter(|p| p.sex == Sex::Female).count();
        if picks.len() != STARTER_COUNT || males != 1 || females != 1 {
            return Err("pick exactly one male and one female".to_string());
        }
        let parts = Story::parts();
        let mut cats = Vec::new();
        for (i, pick) in picks.iter().enumerate() {
            if !parts.types.iter().any(|t| t.id == pick.type_id) {
                return Err(format!("unknown type '{}'", pick.type_id));
            }
            let colour = parts
                .colours
                .iter()
                .find(|c| c.id == pick.colour_id)
                .ok_or_else(|| format!("unknown colour '{}'", pick.colour_id))?;
            let spec = CoatSpec { base: pick.type_id.clone(), palette: colour.palette.clone() };
            cats.push(StoryCat::new_starting(
                pick.sex,
                spec,
                pick.type_id.clone(),
                ColourRef::Named(colour.id.clone()),
                now_unix_ms - ADULT_AGE_MS,
                true,
                i,
                now_unix_ms,
            ));
        }
        self.cats = cats;
        let mut rng = Rng::new(u64::from(self.rng_state));
        self.next_pickup_ms = now_unix_ms + Story::next_pickup_delay_ms(&mut rng);
        self.next_breed_check_ms = now_unix_ms + BREED_CHECK_EVERY_MS;
        self.rng_state = rng.state();
        self.saved_unix_ms = now_unix_ms;
        Ok(vec![StoryOut::PushConfig, StoryOut::Save])
    }

    /// Clears sleep (model or manual) and sets the 5-minute wake grace.
    pub fn wake(&mut self, cat: usize, now_unix_ms: i64) -> Result<Vec<StoryOut>, String> {
        let c = self.cats.get_mut(cat).ok_or_else(|| format!("no cat {cat}"))?;
        c.asleep = false;
        if c.user_mode == "sleep" {
            c.user_mode = if cat == 0 { "follow" } else { "roam" }.to_string();
        }
        c.wake_grace_until_ms = now_unix_ms + WAKE_GRACE_MS;
        Ok(vec![StoryOut::PushConfig, StoryOut::Save])
    }

    /// Extras accept `roam|sleep`, cat 0 also `follow`.
    pub fn set_user_mode(&mut self, cat: usize, mode: &str) -> Result<(), String> {
        let allowed = if cat == 0 { &["follow", "roam", "sleep"][..] } else { &["roam", "sleep"][..] };
        if !allowed.contains(&mode) {
            return Err(format!("mode '{mode}' is not allowed for cat {cat}"));
        }
        let c = self.cats.get_mut(cat).ok_or_else(|| format!("no cat {cat}"))?;
        c.user_mode = mode.to_string();
        Ok(())
    }

    /// Drops every live pickup uncredited (mode switch, reset).
    pub fn clear(&mut self) -> Vec<StoryOut> {
        self.live.clear();
        vec![StoryOut::Clear]
    }

    /// The helper restarted: live pickups are lost uncredited.
    pub fn on_overlay_restart(&mut self) {
        self.live.clear();
    }

    /// One random eligible pair per check; an event roll; then the pity roll.
    fn breed_check(&mut self, rng: &mut Rng, now_unix_ms: i64, out: &mut Vec<StoryOut>) {
        let mut pairs = Vec::new();
        for (f, father) in self.cats.iter().enumerate() {
            for (m, mother) in self.cats.iter().enumerate() {
                if father.sex == Sex::Male && mother.sex == Sex::Female && father.breed_eligible(now_unix_ms) && mother.breed_eligible(now_unix_ms) {
                    pairs.push((f, m));
                }
            }
        }
        if pairs.is_empty() {
            return;
        }
        let (f, m) = pairs[(rng.next() * pairs.len() as f64) as usize];
        let avg = (self.cats[f].needs.happiness + self.cats[m].needs.happiness) / 2.0;
        if rng.next() < breed_event_chance(avg) {
            self.try_birth(rng, f, m, now_unix_ms, out);
        }
    }

    /// One breeding attempt: success chance `min(1, 0.10 x (pity + 1))`, pity resets on success.
    pub(crate) fn try_birth(&mut self, rng: &mut Rng, father: usize, mother: usize, now_unix_ms: i64, out: &mut Vec<StoryOut>) -> bool {
        if rng.next() >= pity_chance(self.pity) {
            self.pity += 1;
            return false;
        }
        self.pity = 0;
        let kitten = self.make_kitten(rng, father, mother, now_unix_ms);
        self.cats.push(kitten);
        out.push(StoryOut::Toast(KITTEN_TOAST.to_string()));
        push_once(out, StoryOut::PushConfig);
        out.push(StoryOut::Save);
        true
    }

    /// Sex 50/50, type from either parent 50/50, colour father 40 % / mother 40 % / blend 20 %.
    pub(crate) fn make_kitten(&self, rng: &mut Rng, father: usize, mother: usize, now_unix_ms: i64) -> StoryCat {
        let (f, m) = (&self.cats[father], &self.cats[mother]);
        let sex = if rng.next() < 0.5 { Sex::Male } else { Sex::Female };
        let type_id = if rng.next() < 0.5 { f.type_id.clone() } else { m.type_id.clone() };
        let roll = rng.next();
        let (colour, mut spec) = if roll < KITTEN_COLOUR_FATHER {
            (f.colour.clone(), f.spec.clone())
        } else if roll < KITTEN_COLOUR_FATHER + KITTEN_COLOUR_MOTHER {
            (m.colour.clone(), m.spec.clone())
        } else {
            let mixed = coatmix::blend(&f.spec, &m.spec).expect("parent palettes are valid colours");
            (ColourRef::Blend(first_colour_id(&f.colour), first_colour_id(&m.colour)), mixed)
        };
        spec.base = type_id.clone();
        StoryCat::new_starting(sex, spec, type_id, colour, now_unix_ms, false, self.cats.len(), now_unix_ms)
    }
}

fn first_colour_id(c: &ColourRef) -> String {
    match c {
        ColourRef::Named(n) | ColourRef::Blend(n, _) => n.clone(),
    }
}
