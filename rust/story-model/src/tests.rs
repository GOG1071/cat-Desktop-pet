use crate::balance::*;
use crate::rng::Rng;
use crate::*;
use serde_json::Value;
use std::path::PathBuf;

const T0: i64 = 1_800_000_000_000;
const HOUR_MS: i64 = 3_600_000;

fn pick(sex: Sex, ty: &str, colour: &str) -> StarterPick {
    StarterPick { sex, type_id: ty.into(), colour_id: colour.into() }
}

fn pair() -> Story {
    let mut s = Story::new(7, T0);
    s.onboard(&[pick(Sex::Male, "kitsune", "kitsune"), pick(Sex::Female, "mochi", "mochi")], T0).unwrap();
    s
}

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("story-model-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn balance_sane() {
    assert!(breed_event_chance(100.0) < 0.05);
    assert!((breed_event_chance(100.0) - 0.04).abs() < 1e-9);
    assert_eq!(pity_chance(9), 1.0);
    assert!(pity_chance(8) < 1.0);
    assert!((TARGET_W_FOOD + TARGET_W_WATER + TARGET_W_SLEEP - 1.0).abs() < 1e-6);
}

#[test]
fn needs_drain() {
    let mut s = pair();
    s.step(3600.0, T0 + HOUR_MS);
    assert_eq!(s.cats[0].needs.food, STARTER_FOOD - FOOD_DRAIN_AWAKE_PER_H);
    assert_eq!(s.cats[0].needs.water, STARTER_WATER - WATER_DRAIN_AWAKE_PER_H);
    // sleep 0 forces sleep (outside the grace)
    let mut s = pair();
    s.cats[0].needs.sleep = 0.5;
    let out = s.step(600.0, T0 + 600_000);
    assert!(s.cats[0].asleep && out.contains(&StoryOut::PushConfig));
    // wake at sleep 3 sets the 5-minute grace: still awake at sleep 0 inside it, asleep after it
    let mut s = pair();
    s.cats[0].needs.sleep = 3.0;
    s.cats[0].asleep = true;
    s.wake(0, T0).unwrap();
    assert_eq!(s.cats[0].wake_grace_until_ms, T0 + WAKE_GRACE_MS);
    s.cats[0].needs.sleep = 0.0;
    s.step(60.0, T0 + 60_000);
    assert!(!s.cats[0].asleep);
    s.step(300.0, T0 + WAKE_GRACE_MS + 60_000);
    assert!(s.cats[0].asleep);
    // asleep for 4 h refills sleep and auto-wakes
    s.cats[0].needs.sleep = 10.0;
    let out = s.step(4.0 * 3600.0, T0 + 5 * HOUR_MS);
    assert!(!s.cats[0].asleep && out.contains(&StoryOut::PushConfig));
}

#[test]
fn needs_emit_only_changes() {
    let mut s = pair();
    s.next_pickup_ms = i64::MAX;
    s.next_breed_check_ms = i64::MAX;
    assert!(s.step(1.0, T0 + 1000).is_empty());
    s.cats[0].needs.food = 20.1;
    let out = s.step(60.0, T0 + 61_000);
    assert!(out.contains(&StoryOut::Toast("Cat 1 is hungry".into())));
}

fn force_spawn(s: &mut Story, now: i64) -> Pickup {
    s.next_pickup_ms = now;
    s.next_breed_check_ms = i64::MAX;
    for o in s.step(1.0, now) {
        if let StoryOut::SpawnPickup(p, _) = o {
            return p;
        }
    }
    panic!("no pickup spawned");
}

#[test]
fn pickups_credit_once() {
    let mut s = pair();
    let p = force_spawn(&mut s, T0 + 1000);
    assert_eq!(p.id, 1);
    let (cash, gems) = (s.cash, s.gems);
    let ev = StoryEvent::Pickup { id: p.id, outcome: PickupOutcome::CaughtByUser };
    assert!(s.on_event(&ev, T0 + 2000).contains(&StoryOut::Save));
    let credited = if p.kind == Currency::Cash { (s.cash - cash, s.gems - gems) } else { (s.gems - gems, s.cash - cash) };
    assert_eq!(credited, (u64::from(p.value), 0));
    assert!(s.on_event(&ev, T0 + 3000).is_empty(), "a second event is ignored");
    let unknown = StoryEvent::Pickup { id: 99, outcome: PickupOutcome::CaughtByUser };
    assert!(s.on_event(&unknown, T0).is_empty());
    // expired leaves the list without credit; ids never repeat; at most 3 live
    let total = s.cash + s.gems;
    let q = force_spawn(&mut s, T0 + 5000);
    assert_eq!(q.id, 2);
    s.on_event(&StoryEvent::Pickup { id: 2, outcome: PickupOutcome::Expired }, T0 + 6000);
    assert_eq!(s.cash + s.gems, total);
    for n in 0..5 {
        s.next_pickup_ms = 0;
        s.step(1.0, T0 + 7000 + n);
    }
    assert!(s.live.len() <= PICKUP_MAX_LIVE);
    // an id survives a save/restart: the counter is saved, live is not
    let dir = temp_dir("ids");
    save::save(&dir, &s).unwrap();
    let mut back = save::load(&dir).unwrap().unwrap();
    assert!(back.live.is_empty() && back.next_pickup_id == s.next_pickup_id);
    // stale and restart drops are uncredited
    let before = (s.cash, s.gems);
    s.step(1.0, T0 + 7000 + PICKUP_TIMEOUT_MS + 10);
    assert!(s.live.iter().all(|p| p.spawned_ms > T0 + 7000));
    s.on_overlay_restart();
    assert!(s.live.is_empty());
    assert_eq!((s.cash, s.gems), before);
    assert_eq!(back.clear(), vec![StoryOut::Clear]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shop_refuses_when_poor() {
    let mut s = pair();
    s.cash = 29;
    assert_eq!(s.buy_and_feed(ShopTarget::All, ShopItem::Food), Err(ShopError::NotEnough));
    assert_eq!((s.cash, s.cats[0].needs.food), (29, STARTER_FOOD), "no partial purchase");
    s.cash = 30;
    s.buy_and_feed(ShopTarget::All, ShopItem::Food).unwrap();
    assert_eq!((s.cash, s.cats[0].needs.food, s.cats[1].needs.food), (0, 100.0, 100.0));
    assert_eq!(s.buy_and_feed(ShopTarget::Cat(5), ShopItem::Water), Err(ShopError::NoSuchCat));
    s.gems = 1;
    assert_eq!(s.buy_and_feed(ShopTarget::All, ShopItem::Treat), Err(ShopError::NotEnough));
    s.buy_and_feed(ShopTarget::Cat(1), ShopItem::Treat).unwrap();
    assert_eq!((s.gems, s.cats[1].needs.water, s.cats[1].needs.happiness), (0, 100.0, 85.0));
}

#[test]
fn interaction_cooldown() {
    let mut s = pair();
    let act = StoryEvent::Act { kind: "greet".into(), cats: vec![0, 1] };
    s.on_event(&act, T0);
    let n = s.cats[0].needs;
    assert_eq!((n.food, n.water, n.sleep, n.happiness), (79.0, 78.0, 78.0, 74.0));
    s.on_event(&act, T0 + 30_000);
    assert_eq!(s.cats[0].needs, n, "inside 60 s nothing counts");
    s.on_event(&StoryEvent::Act { kind: "nap".into(), cats: vec![0] }, T0 + 60_000);
    assert_eq!(s.cats[0].needs.happiness, 77.0);
    assert_eq!(s.cats[0].needs.food, 79.0);
    s.on_event(&StoryEvent::Act { kind: "poke".into(), cats: vec![1] }, T0 + 60_000);
    assert_eq!(s.cats[1].needs.happiness, 77.0);
    assert_eq!(s.cats[1].needs.food, 78.5);
}

#[test]
fn pity_reaches_certain_on_tenth() {
    let mut exact_tenth = 0;
    for seed in 0..20_000u64 {
        let mut s = pair();
        let mut rng = Rng::new(seed);
        let mut out = Vec::new();
        let mut attempts = 0;
        while !s.try_birth(&mut rng, 0, 1, T0, &mut out) {
            attempts += 1;
            assert_eq!(s.pity, attempts);
            assert!(attempts < 10, "the 10th attempt must succeed");
        }
        if attempts == 9 {
            exact_tenth += 1;
        }
        assert_eq!((s.pity, s.cats.len()), (0, 3));
        assert!(out.contains(&StoryOut::Toast(KITTEN_TOAST.into())));
    }
    assert!(exact_tenth > 0, "some seed fails nine times, proving the tenth is forced");
}

#[test]
fn blend_is_midpoint() {
    let spec = |fur: &str, ear: Option<&str>| CoatSpec {
        base: "kitsune".into(),
        palette: [("fur".to_string(), Some(fur.to_string())), ("innerEar".to_string(), ear.map(str::to_string))].into(),
    };
    let m = coatmix::blend(&spec("#000000", Some("rgba(0,0,0,0.2)")), &spec("#FFFFFF", Some("rgba(100,50,0,0.6)"))).unwrap();
    assert_eq!(m.palette["fur"].as_deref(), Some("rgba(128,128,128,1)"));
    assert_eq!(m.palette["innerEar"].as_deref(), Some("rgba(50,25,0,0.4)"));
    let one_sided = coatmix::blend(&spec("#102030", None), &spec("#304050", Some("#FFFFFF"))).unwrap();
    assert_eq!(one_sided.palette["fur"].as_deref(), Some("rgba(32,48,64,1)"));
    assert_eq!(one_sided.palette["innerEar"], None);
    assert!(coatmix::blend_colour("red", "#000000").is_err());
}

#[test]
fn offline_capped() {
    let mut a = pair();
    let mut b = pair();
    a.resume(T0 + 20 * HOUR_MS);
    b.resume(T0 + 8 * HOUR_MS);
    assert_eq!(a.cats[0].needs, b.cats[0].needs);
    assert_eq!(a.cats[0].needs.food, STARTER_FOOD - 8.0 * FOOD_DRAIN_ASLEEP_PER_H);
    assert_eq!(a.cats[0].needs.water, STARTER_WATER - 8.0 * WATER_DRAIN_ASLEEP_PER_H);
    let mut c = pair();
    c.resume(T0 - HOUR_MS);
    assert_eq!(c.cats[0].needs.food, STARTER_FOOD, "a clock that went backwards counts as 0");
}

#[test]
fn save_roundtrip_corrupt_reset() {
    let dir = temp_dir("save");
    assert_eq!(save::load(&dir).unwrap(), None);
    let mut s = pair();
    s.cash = 123;
    save::save(&dir, &s).unwrap();
    assert_eq!(save::load(&dir).unwrap().unwrap(), s);
    assert!(!dir.join(save::TMP_FILE).exists());
    // a truncated file is an error and stays byte-identical
    let path = dir.join(save::FILE);
    let good = std::fs::read(&path).unwrap();
    let cut = good[..good.len() / 2].to_vec();
    std::fs::write(&path, &cut).unwrap();
    let e = save::load(&dir).unwrap_err();
    assert!(e.path.ends_with(save::FILE) && !e.message.is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), cut);
    // reset of the corrupt file keeps its bytes under a corrupt-<ms> name
    save::reset(&dir).unwrap();
    assert!(!path.exists());
    let kept: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(kept.len(), 1);
    assert!(kept[0].file_name().unwrap().to_string_lossy().starts_with(save::CORRUPT_PREFIX));
    assert_eq!(std::fs::read(&kept[0]).unwrap(), cut);
    // a newer version is an error too; reset of a good file removes it
    let mut newer: Value = serde_json::from_slice(&good).unwrap();
    newer["version"] = 2.into();
    std::fs::write(&path, serde_json::to_vec(&newer).unwrap()).unwrap();
    assert!(save::load(&dir).unwrap_err().message.contains("newer"));
    std::fs::remove_file(&path).unwrap();
    std::fs::write(dir.join(save::TMP_FILE), b"x").unwrap();
    save::save(&dir, &s).unwrap();
    save::reset(&dir).unwrap();
    assert!(!path.exists() && !dir.join(save::TMP_FILE).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

fn spec(base: &str, fur: &str, rim: &str, ear: Option<&str>) -> CoatSpec {
    let mut palette: std::collections::BTreeMap<String, Option<String>> =
        ["shadeTop", "shadeBot", "nose", "blush"].iter().map(|k| (k.to_string(), None)).collect();
    palette.insert("fur".into(), Some(fur.into()));
    palette.insert("rim".into(), Some(rim.into()));
    palette.insert("innerEar".into(), ear.map(str::to_string));
    CoatSpec { base: base.into(), palette }
}

fn fixture_lines() -> Vec<(String, String)> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../cat-engine/tests/fixtures/story-protocol.jsonl");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let v: Value = serde_json::from_str(l).unwrap();
            (v["dir"].as_str().unwrap().to_string(), v["line"].as_str().unwrap().to_string())
        })
        .collect()
}

/// Parses `c {...}` / `a {...}` to JSON.
fn payload(line: &str) -> Value {
    serde_json::from_str(&line[2..]).unwrap()
}

#[test]
fn fixture_roundtrip() {
    let mut s = Story::new(1, T0);
    let cat = |i: usize, sex, spec: CoatSpec, mode: &str| {
        StoryCat {
            sex,
            type_id: spec.base.clone(),
            colour: ColourRef::Named("x".into()),
            spec,
            needs: Needs { food: 80.0, water: 80.0, sleep: 80.0, happiness: 70.0 },
            asleep: false,
            user_mode: if i == 0 { "follow" } else { mode }.into(),
            born_unix_ms: T0 - ADULT_AGE_MS,
            starter: true,
            last_interaction_ms: 0,
            wake_grace_until_ms: 0,
        }
    };
    let mut c0 = cat(0, Sex::Male, spec("kitsune", "#FFFDF8", "#E8D9C6", Some("#F7C9C9")), "roam");
    c0.spec.palette.insert("shadeTop".into(), Some("#F3E6D6".into()));
    c0.spec.palette.insert("shadeBot".into(), Some("#E2D0BC".into()));
    c0.spec.palette.insert("nose".into(), Some("#E89AA5".into()));
    c0.spec.palette.insert("blush".into(), Some("rgba(255,170,170,0.35)".into()));
    let c1 = cat(1, Sex::Female, spec("mainecoon", "#8A6A4E", "#5A4230", None), "roam");
    let mut c2 = cat(2, Sex::Male, spec("shorthair", "rgba(186,158,132,1)", "rgba(120,96,76,1)", Some("rgba(200,170,160,1)")), "sleep");
    c2.born_unix_ms = T0; // a newborn: scale factor 0.55
    c2.needs.food = 0.0; // starving: speed 0.6
    s.cats = vec![c0, c1, c2];

    let pickup = |id, kind, catcher| Pickup { id, kind, value: 5, catcher, spawned_ms: T0 };
    let mut encoded = vec![
        proto::config_line(&s, 0.85, T0),
        proto::spawn_line(&pickup(1, Currency::Cash, None), 0.25),
        proto::spawn_line(&pickup(2, Currency::Gem, Some(1)), 0.6),
        proto::spawn_line(&pickup(3, Currency::Cash, Some(0)), 0.9),
        proto::toast_line("A kitten was born!"),
        proto::clear_line(),
    ]
    .into_iter();
    let (mut ins, mut outs) = (0, 0);
    for (dir, line) in fixture_lines() {
        if dir == "in" {
            let mine = encoded.next().expect("fixture has more in lines than the encoder produced");
            assert_eq!(payload(&mine), payload(&line), "in line {ins}");
            ins += 1;
        } else {
            let ev = proto::decode(&line).unwrap_or_else(|e| panic!("{line}: {e}"));
            let t = serde_json::from_str::<Value>(&line).unwrap()["t"].as_str().unwrap().to_string();
            assert_eq!(ev.is_some(), t == "pickup" || t == "act", "{line}");
            outs += 1;
        }
    }
    assert!(encoded.next().is_none() && ins == 6 && outs > 8);
    assert_eq!(proto::ready_caps(&fixture_lines()[0].1), Some(vec!["story".to_string()]));
    assert!(proto::decode(r#"{"t":"pickup","id":1,"ev":"caught"}"#).is_err());
    assert!(proto::decode(r#"{"t":"act","kind":"dance","cats":[0]}"#).is_err());
}

#[test]
fn user_mode_setter() {
    let mut s = pair();
    s.cats.push(s.cats[1].clone());
    s.set_user_mode(0, "follow").unwrap();
    assert_eq!(proto::config_fields(&s, 0.85, T0)["mode"], "follow");
    assert!(s.set_user_mode(1, "follow").is_err());
    assert!(s.set_user_mode(1, "dance").is_err());
    assert!(s.set_user_mode(9, "roam").is_err());
    s.set_user_mode(1, "sleep").unwrap();
    assert_eq!(proto::config_fields(&s, 0.85, T0)["extraCats"][0]["mode"], "sleep");
    assert_eq!(proto::config_fields(&s, 0.85, T0)["extraCats"][1]["mode"], "roam");
}

#[test]
fn new_start_values() {
    let s = Story::new(3, T0);
    assert_eq!((s.cash, s.gems, s.pity, s.cats.len()), (60, 2, 0, 0));
    assert!(s.next_pickup_ms >= T0 + 180_000 && s.next_pickup_ms <= T0 + 360_000);
    assert_eq!(s.next_breed_check_ms, T0 + 600_000);
    let parts = Story::parts();
    assert_eq!(parts.types.len(), 10);
    assert!(parts.colours.iter().all(|c| parts.colour_fields.iter().all(|f| c.palette.contains_key(f)) && c.palette.len() == 7));
}

#[test]
fn onboard_and_wake() {
    let mut s = Story::new(1, T0);
    let m = |t: &str| pick(Sex::Male, t, "kitsune");
    let f = |t: &str| pick(Sex::Female, t, "kitsune");
    assert!(s.onboard(&[m("kitsune"), m("mochi")], T0).is_err());
    assert!(s.onboard(&[], T0).is_err());
    assert!(s.onboard(&[m("nope"), f("mochi")], T0).is_err());
    assert!(s.onboard(&[m("kitsune"), pick(Sex::Female, "mochi", "nope")], T0).is_err());
    assert!(s.cats.is_empty());
    s.onboard(&[m("kitsune"), f("mochi")], T0).unwrap();
    assert!(s.onboard(&[m("kitsune"), f("mochi")], T0).is_err(), "a second onboard is refused");
    for c in &s.cats {
        assert_eq!(c.needs, Needs { food: 80.0, water: 80.0, sleep: 80.0, happiness: 70.0 });
        assert!(c.starter && c.is_adult(T0));
    }
    assert_eq!(s.cats[1].spec.base, "mochi");
    s.cats[0].needs.sleep = 3.0;
    s.cats[0].asleep = true;
    s.wake(0, T0).unwrap();
    s.step(120.0, T0 + 120_000);
    assert!(!s.cats[0].asleep);
    assert!(s.wake(7, T0).is_err());
}

#[test]
fn manual_sleep_counts() {
    let mut s = pair();
    s.set_user_mode(1, "sleep").unwrap();
    assert!(s.cats[1].effective_sleep());
    s.step(3600.0, T0 + HOUR_MS);
    assert_eq!(s.cats[1].needs.food, STARTER_FOOD - FOOD_DRAIN_ASLEEP_PER_H);
    assert_eq!(s.cats[1].needs.sleep, 100.0);
    assert_eq!(s.cats[0].needs.food, STARTER_FOOD - FOOD_DRAIN_AWAKE_PER_H);
    // never a catcher
    for i in 0..200 {
        s.next_pickup_ms = 0;
        s.next_breed_check_ms = i64::MAX;
        for o in s.step(1.0, T0 + HOUR_MS + i * 1000) {
            if let StoryOut::SpawnPickup(p, _) = o {
                assert_ne!(p.catcher, Some(1));
            }
        }
    }
    // never breeding-eligible; wake returns it to roam
    for c in &mut s.cats {
        c.needs = Needs { food: 90.0, water: 90.0, sleep: 90.0, happiness: 90.0 };
    }
    let now = T0 + 2 * HOUR_MS;
    assert!(s.cats[0].breed_eligible(now) && !s.cats[1].breed_eligible(now));
    s.wake(1, now).unwrap();
    assert_eq!(s.cats[1].user_mode, "roam");
    assert!(!s.cats[1].effective_sleep() && s.cats[1].breed_eligible(now));
}

#[test]
fn kitten_inheritance_and_growth() {
    let mut s = pair();
    let mut rng = Rng::new(42);
    let (mut father, mut mother, mut mix, mut ftype) = (0, 0, 0, 0);
    let n = 3000;
    for _ in 0..n {
        let k = s.make_kitten(&mut rng, 0, 1, T0);
        assert_eq!(k.spec.base, k.type_id);
        assert_eq!(k.scale_factor(T0), 0.55);
        match &k.colour {
            ColourRef::Named(c) if c == "kitsune" => father += 1,
            ColourRef::Named(c) if c == "mochi" => mother += 1,
            ColourRef::Blend(..) => mix += 1,
            other => panic!("{other:?}"),
        }
        if k.type_id == "kitsune" {
            ftype += 1;
        }
    }
    let pct = |c: i32| f64::from(c) / f64::from(n) * 100.0;
    assert!((pct(father) - 40.0).abs() < 3.0 && (pct(mother) - 40.0).abs() < 3.0 && (pct(mix) - 20.0).abs() < 3.0);
    assert!((pct(ftype) - 50.0).abs() < 3.0);
    // scale and adulthood by age
    let k = s.make_kitten(&mut rng, 0, 1, T0);
    s.cats.push(k);
    let kitten = &s.cats[2];
    let at = |h: i64| T0 + h * HOUR_MS;
    assert!((kitten.scale_factor(at(12)) - 0.775).abs() < 1e-9 && kitten.scale_factor(at(24)) == 1.0);
    let mut grown = kitten.clone();
    grown.needs = Needs { food: 90.0, water: 90.0, sleep: 90.0, happiness: 90.0 };
    assert!(!grown.breed_eligible(at(23)) && grown.breed_eligible(at(24)));
}

#[test]
fn chances_monotonic() {
    let (mut c, mut b) = (0.0, 0.0);
    for h in 0..=100 {
        let (cc, bb) = (catch_chance(h as f32), breed_event_chance(h as f32));
        assert!(cc >= c && bb >= b);
        (c, b) = (cc, bb);
    }
    assert!((catch_chance(0.0) - 0.05).abs() < 1e-9 && (catch_chance(100.0) - 0.35).abs() < 1e-9);
    assert!((breed_event_chance(0.0) - 0.01).abs() < 1e-9 && (breed_event_chance(100.0) - 0.04).abs() < 1e-9);
}
