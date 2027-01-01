//! Story-mode engine behaviour (contract C2): spec coats and indexes, pickups, catching, events, frame items.
//! The shared fixture `tests/fixtures/story-protocol.jsonl` fixes the message shapes; the Sandbox stays silent.

use cat_engine::{HostCmd, Item, StepOut, World};
use serde_json::{json, Value};

const FRAME_MS: f64 = 1000.0 / 60.0;

struct Sim {
    w: World,
    now: f64,
    /// Every story line emitted so far (pickup, act, log).
    lines: Vec<Value>,
    last: Option<StepOut>,
    yarn_msgs: Vec<Value>,
}

impl Sim {
    fn new(seed: u64, config: Value) -> Sim {
        let mut s = Sim { w: World::new(seed), now: 1000.0, lines: Vec::new(), last: None, yarn_msgs: Vec::new() };
        s.w.apply(&HostCmd::Resize { w: 1920.0, h: 1080.0, scale: 1.0 }, s.now);
        s.cfg(config);
        s.w.apply(&HostCmd::Fast("b:0,0,1920,1080".into()), s.now);
        s.w.apply(&HostCmd::Fast("m:960,540".into()), s.now);
        s
    }
    fn cfg(&mut self, config: Value) {
        self.w.apply(&HostCmd::Config { silent: true, config }, self.now);
    }
    fn action(&mut self, action: &str, payload: Value) {
        self.w.apply(&HostCmd::Action { action: action.into(), payload }, self.now);
    }
    fn fast(&mut self, m: &str) {
        self.w.apply(&HostCmd::Fast(m.into()), self.now);
    }
    fn step(&mut self) -> &StepOut {
        self.now += FRAME_MS;
        let out = self.w.step(FRAME_MS / 1000.0, self.now);
        self.lines.extend(out.story_out.iter().cloned());
        if let Some(y) = &out.yarn_msg {
            self.yarn_msgs.push(y.clone());
        }
        self.last = Some(out);
        self.last.as_ref().unwrap()
    }
    fn run(&mut self, secs: f64) {
        for _ in 0..(secs * 60.0) as usize {
            self.step();
        }
    }
    fn pickups(&self) -> Vec<(f64, f64)> {
        self.last.as_ref().map_or(Vec::new(), |o| o.frame.items.iter().filter_map(|i| if let Item::Pickup(p) = i { Some((p.x, p.y)) } else { None }).collect())
    }
    fn count(&self, t: &str, ev: &str) -> usize {
        self.lines.iter().filter(|l| l["t"] == t && l["ev"] == ev).count()
    }
    /// Everything emitted so far, the events the last input queued included (they leave with the next step).
    fn take(&mut self) -> Vec<Value> {
        self.step();
        std::mem::take(&mut self.lines)
    }
}

fn story(extra: Value) -> Value {
    let mut c = json!({ "story": true, "mode": "follow", "cursorOffset": 0 });
    for (k, v) in extra.as_object().unwrap() {
        c[k] = v.clone();
    }
    c
}

fn coats(s: &mut Sim) -> Vec<String> {
    let out = s.step();
    let mut v: Vec<String> = out.frame.items.iter().filter_map(|i| if let Item::Cat(_, o) = i { Some(o.coat.clone()) } else { None }).collect();
    v.sort();
    v
}

#[test]
fn story_keeps_indexes_and_speed() {
    let palette = json!({ "fur": "#888888", "rim": "#444444" });
    let mut s = Sim::new(3, story(json!({
        "coat": "tuxedo",
        "extraCats": [
            { "coat": "mainecoon", "mode": "roam", "scale": 0.85 },
            { "coat": "not-a-coat", "mode": "roam", "scale": 0.85 },
            { "coat": "shorthair", "mode": "sleep", "scale": 0.85, "spec": { "base": "shorthair", "palette": palette } },
        ],
    })));
    let c = coats(&mut s);
    assert_eq!(s.w.probe().len(), 4, "an unknown base keeps its slot");
    assert_eq!(c.iter().filter(|k| *k == "kitsune").count(), 1, "the unknown base draws the default coat: {c:?}");
    assert!(c.contains(&"tuxedo".to_string()) && c.contains(&"mainecoon".to_string()), "{c:?}");
    assert!(c.iter().any(|k| k == "shorthair" || k.starts_with("spec:")), "spec slot draws its key or the base: {c:?}");
    assert!(s.lines.iter().any(|l| l["t"] == "log"), "the unknown base is logged");
    // Sandbox still drops an unknown coat.
    let mut sb = Sim::new(3, json!({ "extraCats": [{ "coat": "not-a-coat" }] }));
    sb.step();
    assert_eq!(sb.w.probe().len(), 1);

    // speed 0.6 needs 1/0.6 of the time for the same leg (follow: no rng in the walk)
    fn leg(speed: f64) -> f64 {
        let mut s = Sim::new(5, story(json!({ "speed": speed })));
        s.run(1.0);
        s.fast("m:1700,300");
        let start = s.now;
        for _ in 0..(60 * 60) {
            s.step();
            let h = s.w.probe()[0].hotspot;
            if (h.0 - 1700.0).hypot(h.1 - 300.0) < 3.0 {
                return s.now - start;
            }
        }
        panic!("the cat never arrived at speed {speed}");
    }
    let (fast, slow) = (leg(1.0), leg(0.6));
    let ratio = slow / fast;
    assert!((ratio - 1.0 / 0.6).abs() <= 0.05 / 0.6, "leg times {fast} vs {slow} ms, ratio {ratio}");
}

#[test]
fn pickup_expires_once() {
    let mut s = Sim::new(1, story(json!({})));
    s.action("storyItem", json!({ "id": 7, "kind": "cash", "x": 0.3, "catcher": null }));
    s.run(0.1);
    s.action("storyItem", json!({ "id": 7, "kind": "gem", "x": 0.8, "catcher": null })); // live id: ignored
    s.run(0.2);
    assert_eq!(s.pickups().len(), 1);
    s.run(9.0);
    assert_eq!(s.count("pickup", "expired"), 0, "still lying at 9 s");
    s.run(5.0);
    assert_eq!(s.count("pickup", "expired"), 1, "{:?}", s.lines);
    assert_eq!(s.count("pickup", "caught"), 0);
    assert!(s.pickups().is_empty());
    s.run(3.0);
    assert_eq!(s.count("pickup", "expired"), 1, "no second event");
    // storyClear drops silently
    s.action("storyItem", json!({ "id": 8, "kind": "gem", "x": 0.5, "catcher": null }));
    s.run(1.0);
    s.take();
    s.action("storyClear", Value::Null);
    s.run(15.0);
    assert!(s.pickups().is_empty());
    assert!(s.lines.iter().all(|l| l["t"] != "pickup"), "a cleared pickup sends no event: {:?}", s.lines);
    let last = s.yarn_msgs.last().expect("yarn msg");
    assert_eq!(last["pickups"], json!([]), "the yarn line reports the empty list");
}

#[test]
fn user_click_catches_with_yarn_off() {
    let mut s = Sim::new(2, story(json!({ "yarnEnabled": false, "extraCats": [] })));
    s.action("storyItem", json!({ "id": 1, "kind": "cash", "x": 0.25, "catcher": null }));
    s.run(3.0);
    let (px, py) = s.pickups()[0];
    let y = s.yarn_msgs.last().expect("yarn line even with yarn off");
    assert_eq!(y["balls"], json!([]));
    assert_eq!(y["pickups"].as_array().unwrap().len(), 1);
    s.take();
    // beside it: no pickup event
    s.fast(&format!("d:0,{},{},2", px + 200.0, py));
    s.fast(&format!("u:0,{},{}", px + 200.0, py));
    s.run(0.1);
    assert_eq!(s.lines.iter().filter(|l| l["t"] == "pickup").count(), 0);
    s.take();
    s.fast(&format!("d:0,{px},{py},2"));
    let lines = s.take();
    // the press is consumed by the pickup: one `caught`, no `poke` from a cat press
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0], json!({ "t": "pickup", "id": 1, "ev": "caught", "by": "user" }));
    s.run(0.1);
    assert!(s.pickups().is_empty());
    s.fast(&format!("d:0,{px},{py},2"));
    assert!(s.take().iter().all(|l| l["t"] != "pickup"), "caught at most once");
}

#[test]
fn cat_catches_before_expiry() {
    for seed in 0..6 {
        let mut s = Sim::new(seed, story(json!({ "mode": "roam", "extraCats": [] })));
        s.run(1.0);
        s.action("storyItem", json!({ "id": 5, "kind": "gem", "x": 0.05, "catcher": 0 }));
        s.run(10.0);
        let got: Vec<&Value> = s.lines.iter().filter(|l| l["t"] == "pickup").collect();
        assert_eq!(got.len(), 1, "seed {seed}: {got:?}");
        assert_eq!(*got[0], json!({ "t": "pickup", "id": 5, "ev": "caught", "by": 0 }), "seed {seed}");
    }
    // a sleeping catcher gives up: the pickup stays for the user and expires
    let mut s = Sim::new(1, story(json!({ "mode": "sleep", "extraCats": [] })));
    s.action("storyItem", json!({ "id": 6, "kind": "cash", "x": 0.05, "catcher": 0 }));
    s.run(14.0);
    assert_eq!(s.count("pickup", "caught"), 0);
    assert_eq!(s.count("pickup", "expired"), 1);
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "num",
        Value::String(_) => "str",
        Value::Array(_) => "arr",
        Value::Object(_) => "obj",
    }
}

fn fixture() -> Vec<(String, String)> {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/story-protocol.jsonl");
    std::fs::read_to_string(p)
        .expect("fixture")
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let v: Value = serde_json::from_str(l).expect("fixture line");
            (v["dir"].as_str().unwrap().to_string(), v["line"].as_str().unwrap().to_string())
        })
        .collect()
}

fn to_cmd(line: &str) -> HostCmd {
    let (ty, rest) = line.split_at(2);
    let v: Value = serde_json::from_str(rest).expect("in line json");
    match ty.trim() {
        "c" => HostCmd::Config { silent: v["silent"].as_bool().unwrap_or(false), config: v["config"].clone() },
        "a" => HostCmd::Action { action: v["action"].as_str().unwrap().to_string(), payload: v["payload"].clone() },
        other => panic!("unexpected in line {other}"),
    }
}

/// `got` matches a fixture `out` line: same `t`; the fixture's keys present with the same kinds (a `yarn` line carries
/// more keys); every other line has exactly the fixture's keys.
fn matches(fix: &Value, got: &Value) -> bool {
    let (Some(f), Some(g)) = (fix.as_object(), got.as_object()) else { return false };
    if f.get("t") != g.get("t") {
        return false;
    }
    if f["t"] != "yarn" && f.len() != g.len() {
        return false;
    }
    f.iter().all(|(k, fv)| {
        g.get(k).is_some_and(|gv| {
            if k == "ev" || k == "kind" {
                fv == gv
            } else {
                kind(fv) == kind(gv) || (k == "by" && matches!(kind(gv), "num" | "str"))
            }
        })
    })
}

#[test]
fn fixture_shapes() {
    let fx = fixture();
    let outs: Vec<Value> = fx.iter().filter(|(d, _)| d == "out").map(|(_, l)| serde_json::from_str(l).unwrap()).collect();
    assert!(outs.len() >= 10);
    let mut s = Sim::new(11, json!({}));
    let mut emitted: Vec<Value> = Vec::new();
    for (dir, line) in &fx {
        if dir != "in" {
            continue;
        }
        s.w.apply(&to_cmd(line), s.now);
        for i in 0..1800 {
            if i == 100 {
                s.fast("d:0,960,560,0");
                s.fast("m:1100,560");
                s.fast("u:0,1100,560");
            }
            s.step();
        }
        emitted.append(&mut s.take());
        emitted.extend(s.yarn_msgs.drain(..));
    }
    let mut seen = std::collections::BTreeSet::new();
    for e in &emitted {
        if e["t"] == "log" {
            continue;
        }
        assert!(outs.iter().any(|o| matches(o, e)), "emitted line matches no fixture out shape: {e}");
        seen.insert(e["t"].as_str().unwrap().to_string());
        if e["t"] == "yarn" {
            for p in e["pickups"].as_array().expect("pickups") {
                assert!(p.as_array().is_some_and(|a| a.len() == 3 && a.iter().all(|n| n.is_number())), "{p}");
            }
        }
        if e["t"] == "act" {
            assert!(e["cats"].as_array().unwrap().iter().all(|c| c.as_u64().is_some_and(|i| i < 3)), "{e}");
        }
    }
    for t in ["yarn", "pickup", "act"] {
        assert!(seen.contains(t), "no {t} line was emitted; saw {seen:?}");
    }

    // A Sandbox config emits nothing Story.
    let mut sb = Sim::new(11, json!({ "mode": "roam", "extraCats": [{ "coat": "mochi", "mode": "roam" }] }));
    sb.action("storyItem", json!({ "id": 1, "kind": "cash", "x": 0.5, "catcher": 0 }));
    sb.fast("d:0,960,560,0");
    sb.fast("d:1,960,560,2");
    sb.run(60.0);
    assert!(sb.lines.is_empty(), "Sandbox story_out: {:?}", sb.lines);
    assert!(sb.pickups().is_empty());
    assert!(sb.yarn_msgs.iter().all(|y| y.get("pickups").is_none()));
}

#[test]
fn act_cats_are_indexes() {
    let two = json!([{ "coat": "mochi", "mode": "roam", "scale": 0.85 }, { "coat": "tuxedo", "mode": "roam", "scale": 0.85 }]);
    let (mut greets, mut acts) = (0, 0);
    for seed in 0..12 {
        let mut s = Sim::new(seed, story(json!({ "mode": "sleep", "extraCats": two.clone() })));
        s.run(0.5);
        s.cfg(story(json!({ "extraCats": [] })));
        s.run(0.5);
        s.cfg(story(json!({ "extraCats": two.clone() })));
        assert_eq!(s.w.probe().len(), 3);
        s.take();
        s.run(240.0);
        for l in s.lines.iter().filter(|l| l["t"] == "act") {
            acts += 1;
            let mut c: Vec<u64> = l["cats"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
            c.sort();
            assert_eq!(c, vec![1, 2], "seed {seed}: {l}");
            if l["kind"] == "greet" {
                greets += 1;
            }
        }
    }
    assert!(acts > 0 && greets > 0, "expected acts between the two extras (acts {acts}, greets {greets})");
}

#[test]
fn user_drag_and_poke_emit() {
    let acts = |s: &mut Sim| -> Vec<Value> { s.take().into_iter().filter(|l| l["t"] == "act").collect() };
    // Follow: a press is one poke on cat 0, a drag past 10 px is one drag
    let mut s = Sim::new(4, story(json!({ "yarnEnabled": false })));
    s.run(1.0);
    s.take();
    s.fast("d:0,960,560,0");
    assert_eq!(acts(&mut s), vec![json!({ "t": "act", "kind": "poke", "cats": [0] })]);
    s.fast("m:990,560");
    s.fast("m:1000,560");
    s.run(0.1);
    assert_eq!(acts(&mut s), vec![json!({ "t": "act", "kind": "drag", "cats": [0] })]);
    s.fast("u:0,1000,560");
    // Roam and Sleep: a click on cat 0 emits none
    for mode in ["roam", "sleep"] {
        let mut s = Sim::new(4, story(json!({ "mode": mode, "yarnEnabled": false })));
        s.run(1.0);
        s.take();
        s.fast("d:0,960,560,0");
        s.fast("u:0,960,560");
        s.run(0.2);
        assert!(acts(&mut s).is_empty(), "{mode}");
    }
    // story off: nothing, even in Follow
    let mut s = Sim::new(4, json!({ "yarnEnabled": false, "mode": "follow" }));
    s.run(1.0);
    s.fast("d:0,960,560,0");
    s.fast("m:1000,560");
    s.run(0.2);
    assert!(s.lines.is_empty());
    // yarn play on pet 1: grab = drag, swat = poke
    let cfg = story(json!({ "extraCats": [{ "coat": "mochi", "mode": "roam", "scale": 0.85 }] }));
    let ball1 = |s: &Sim| -> (f64, f64) {
        let b = s.yarn_msgs.last().expect("yarn line")["balls"][1].clone();
        (b[0].as_f64().unwrap(), b[1].as_f64().unwrap())
    };
    let mut s = Sim::new(4, cfg.clone());
    s.run(0.2);
    let (bx, by) = ball1(&s);
    s.take();
    s.fast(&format!("d:0,{bx},{by},2"));
    assert_eq!(acts(&mut s), vec![json!({ "t": "act", "kind": "drag", "cats": [1] })]);
    let mut s = Sim::new(4, cfg);
    s.run(0.2);
    let (bx, by) = ball1(&s);
    s.take();
    s.fast(&format!("d:1,{bx},{by},2"));
    assert_eq!(acts(&mut s), vec![json!({ "t": "act", "kind": "poke", "cats": [1] })]);
}

#[test]
fn pickup_in_frame() {
    let mut s = Sim::new(9, story(json!({})));
    s.action("storyItem", json!({ "id": 1, "kind": "gem", "x": 0.5, "catcher": null }));
    let out = s.step();
    let view = out.frame.items.iter().find_map(|i| if let Item::Pickup(p) = i { Some(*p) } else { None }).expect("Item::Pickup");
    let boxed = out.frame.dirty.iter().any(|r| r.x0 < view.x && view.x < r.x1 && r.y0 < view.y && view.y < r.y1);
    assert!(boxed, "the pickup's box is in the damage list");
    assert_eq!(view.alpha, 1.0);
    s.run(14.0);
    assert!(s.pickups().is_empty(), "none after it expired");
    let out = s.last.as_ref().unwrap();
    assert!(out.frame.items.iter().all(|i| !matches!(i, Item::Pickup(_))));
}
