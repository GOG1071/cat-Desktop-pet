//! Trace replay (contract C4.4): the 6 scenarios x 20 seeds x 10 s recorded from the real JS (`tools/golden/
//! trace-behaviour.mjs`) are replayed through `World`, with the host's 30 Hz tick pacing, and compared on:
//!   - state transitions: same cat, same from/to, same order, time within one display frame;
//!   - positions: cat ground point and hotspot, ball centre, every 3rd frame, within 0.5 px (ball: 0.5 px as well);
//!   - sounds: one-shot starts (name, rate) and loop starts, same order, time within one frame, rate within 1e-3.
//! A run that differs is a divergence; more than `MAX_FLIP_RUNS` (2) of the 120 fail the test (C4.4).
//! Env: `TRACE_ONLY=<scenario>`, `TRACE_SEED=<n>`, `TRACE_VERBOSE=1` (print every divergence).

use cat_engine::{AudioFrame, HostCmd, World};
use serde_json::Value;
use std::path::PathBuf;

const MAX_FLIP_RUNS: usize = 2;
const FRAME_MS: f64 = 1000.0 / 60.0;
const SCENARIOS: [&str; 6] = ["follow", "roam", "social", "yarn", "drag", "toast_sound"];

fn traces_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/traces")
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("number expected, got {v}"))
}

#[derive(Debug, PartialEq, Clone)]
struct Sound {
    t: f64,
    what: String,
    rate: f64,
}

/// The audio ops the page made, reduced to what a listener hears: loop starts and one-shot starts.
fn js_sounds(run: &Value) -> Vec<Sound> {
    let mut out = Vec::new();
    for op in run["audio"].as_array().expect("audio") {
        if op["op"] == "start" {
            let looped = op["loop"].as_bool().unwrap_or(false);
            let name = op["buf"].as_str().unwrap_or("?").to_string();
            out.push(Sound { t: f(&op["t"]), what: if looped { format!("loop:{name}") } else { name }, rate: f(&op["rate"]) });
        }
    }
    out
}

struct Replay {
    transitions: Vec<(f64, usize, String, String)>,
    samples: Vec<(f64, Vec<(f64, f64, f64, f64, f64, f64, f64)>)>,
    sounds: Vec<Sound>,
}

fn replay(run: &Value) -> Replay {
    let seed = run["seed"].as_u64().expect("seed");
    let start = f(&run["start_ms"]);
    let frames = run["frames"].as_u64().expect("frames") as usize;
    let inputs = run["inputs"].as_array().expect("inputs");
    let mut max_fps = f(&run["config0"]["maxFps"]);
    let mut w = World::new(seed);
    let mut next_in = 0;
    let mut prev_ts: Option<f64> = None;
    let mut tick_at = Some(start + FRAME_MS); // the first requestAnimationFrame
    let mut prev_state: Vec<Option<String>> = Vec::new();
    let mut rep = Replay { transitions: Vec::new(), samples: Vec::new(), sounds: Vec::new() };
    let mut loops_on = [false; 3];
    let record_audio = |a: &AudioFrame, t: f64, loops_on: &mut [bool; 3], out: &mut Vec<Sound>| {
        for o in &a.one_shots {
            out.push(Sound { t, what: o.name.clone(), rate: o.rate });
        }
        for (i, l) in a.loops.iter().enumerate() {
            if l.on && !loops_on[i] {
                out.push(Sound { t, what: format!("loop:{}", l.name), rate: l.rate });
            }
            loops_on[i] = l.on;
        }
    };
    for frame in 0..frames {
        let now_in = start + frame as f64 * FRAME_MS;
        while next_in < inputs.len() && inputs[next_in]["f"].as_u64() == Some(frame as u64) {
            let i = &inputs[next_in];
            next_in += 1;
            match i["k"].as_str().expect("k") {
                "fast" => w.apply(&HostCmd::Fast(i["s"].as_str().expect("s").to_string()), now_in),
                "config" => {
                    if let Some(m) = i["config"]["maxFps"].as_f64() {
                        max_fps = m;
                    }
                    w.apply(&HostCmd::Config { silent: i["silent"].as_bool().unwrap_or(true), config: i["config"].clone() }, now_in)
                }
                "action" => w.apply(&HostCmd::Action { action: i["action"].as_str().expect("action").to_string(), payload: i["payload"].clone() }, now_in),
                "resize" => w.apply(&HostCmd::Resize { w: f(&i["w"]), h: f(&i["h"]), scale: f(&i["dpr"]) }, now_in),
                k => panic!("unknown input kind {k}"),
            }
        }
        let now = start + (frame + 1) as f64 * FRAME_MS;
        let t = ((now - start) * 1e3).round() / 1e3;
        if tick_at.is_some_and(|d| d <= now + 1e-9) {
            // JS: dt = min((ts - (prevTs || ts - 16)) / 1000, 0.05)
            let dt = ((now - prev_ts.unwrap_or(now - 16.0)) / 1000.0).min(0.05);
            prev_ts = Some(now);
            tick_at = if max_fps > 0.0 { Some(now + (1000.0 / max_fps - 6.0).max(0.0)) } else { Some(now + 1e-6) };
            if dt > 0.0 {
                let out = w.step(dt, now);
                record_audio(&out.audio, t, &mut loops_on, &mut rep.sounds);
            }
        }
        let probe = w.probe();
        if prev_state.len() < probe.len() {
            prev_state.resize(probe.len(), None);
        }
        for (i, p) in probe.iter().enumerate() {
            if prev_state[i].as_deref() != Some(p.state) {
                rep.transitions.push((t, i, prev_state[i].clone().unwrap_or_default(), p.state.to_string()));
                prev_state[i] = Some(p.state.to_string());
            }
        }
        if frame % 3 == 0 {
            rep.samples.push((t, probe.iter().map(|p| (p.x, p.y, p.hotspot.0, p.hotspot.1, p.yarn.0, p.yarn.1, p.yarn.2)).collect()));
        }
    }
    rep
}

/// First difference between the JS run and the replay, or None.
fn compare(run: &Value, rep: &Replay) -> Option<String> {
    let jt = run["transitions"].as_array().expect("transitions");
    for (k, (a, b)) in jt.iter().zip(rep.transitions.iter()).enumerate() {
        let (jt_t, jp) = (f(&a["t"]), a["pet"].as_u64().expect("pet") as usize);
        let from = a["from"].as_str().unwrap_or("");
        let to = a["to"].as_str().expect("to");
        if jp != b.1 || from != b.2 || to != b.3 || (jt_t - b.0).abs() > FRAME_MS + 1e-3 {
            return Some(format!("transition #{k}: JS t={jt_t} pet{jp} {from}->{to}, Rust t={} pet{} {}->{}", b.0, b.1, b.2, b.3));
        }
    }
    if jt.len() != rep.transitions.len() {
        return Some(format!("transition count: JS {}, Rust {}", jt.len(), rep.transitions.len()));
    }
    let js = js_sounds(run);
    for (k, (a, b)) in js.iter().zip(rep.sounds.iter()).enumerate() {
        if a.what != b.what || (a.t - b.t).abs() > FRAME_MS + 1e-3 || (a.rate - b.rate).abs() > 1e-3 {
            return Some(format!("sound #{k}: JS t={} {} x{:.4}, Rust t={} {} x{:.4}", a.t, a.what, a.rate, b.t, b.what, b.rate));
        }
    }
    if js.len() != rep.sounds.len() {
        return Some(format!("sound count: JS {}, Rust {}", js.len(), rep.sounds.len()));
    }
    for (sj, sr) in run["samples"].as_array().expect("samples").iter().zip(rep.samples.iter()) {
        let t = f(&sj["t"]);
        for (i, p) in sj["pets"].as_array().expect("pets").iter().enumerate() {
            let (Some(p), Some(r)) = (p.as_array(), sr.1.get(i)) else { continue };
            let (jx, jy, jhx, jhy) = (f(&p[0]), f(&p[1]), f(&p[3]), f(&p[4]));
            for (name, a, b) in [("x", jx, r.0), ("y", jy, r.1), ("hotX", jhx, r.2), ("hotY", jhy, r.3)] {
                if !((a - b).abs() <= 0.5) {
                    return Some(format!("t={t} pet{i} {name}: JS {a}, Rust {b}"));
                }
            }
        }
        for (i, y) in sj["yarn"].as_array().expect("yarn").iter().enumerate() {
            let Some(r) = sr.1.get(i) else { continue };
            for (k, (a, b)) in [(0, r.4), (1, r.5), (2, r.6)].into_iter().map(|(k, b)| (f(&y[k]), b)).enumerate() {
                if !((a - b).abs() <= 0.5) {
                    return Some(format!("t={t} yarn{i}[{k}]: JS {a}, Rust {b}"));
                }
            }
        }
    }
    None
}

#[test]
fn trace_replay() {
    let only = std::env::var("TRACE_ONLY").ok();
    let seed_only = std::env::var("TRACE_SEED").ok().and_then(|s| s.parse::<u64>().ok());
    let verbose = std::env::var("TRACE_VERBOSE").is_ok();
    let (mut total, mut failed) = (0usize, 0usize);
    let mut checked = (0usize, 0usize, 0usize);
    for name in SCENARIOS {
        if only.as_deref().is_some_and(|o| o != name) {
            continue;
        }
        let text = std::fs::read_to_string(traces_dir().join(format!("{name}.json"))).expect("trace file");
        let doc: Value = serde_json::from_str(&text).expect("trace json");
        let (mut ok, mut n) = (0, 0);
        for run in doc["runs"].as_array().expect("runs") {
            if seed_only.is_some_and(|s| Some(s) != run["seed"].as_u64()) {
                continue;
            }
            n += 1;
            let rep = std::panic::catch_unwind(|| replay(run));
            match rep {
                Ok(rep) => match compare(run, &rep) {
                    None => {
                        ok += 1;
                        checked.0 += run["transitions"].as_array().map_or(0, |a| a.len());
                        checked.1 += js_sounds(run).len();
                        checked.2 += run["samples"].as_array().map_or(0, |a| a.len());
                    }
                    Some(d) => {
                        if verbose || only.is_some() {
                            println!("DIVERGE {name} seed {}: {d}", run["seed"]);
                        }
                    }
                },
                Err(_) => println!("PANIC {name} seed {}", run["seed"]),
            }
        }
        println!("trace {name}: {ok}/{n} runs match");
        total += n;
        failed += n - ok;
    }
    println!("trace checked on matching runs: {} transitions, {} sound starts, {} sample rows", checked.0, checked.1, checked.2);
    println!("trace total: {}/{} runs match, {failed} diverge (limit {MAX_FLIP_RUNS})", total - failed, total);
    assert!(failed <= MAX_FLIP_RUNS, "{failed} of {total} runs diverge from the JS traces (more than {MAX_FLIP_RUNS} ulp-flip seeds)");
}

// ---------------------------------------------------------------------------------------------------- clips (C4.3)
use cat_engine::behaviour::{chan::*, clips::*};

/// Every clip, the 5 sits, the stretch family sampled at 61 points equal the JS within 1e-9. The reference is dumped
/// from `www/engine/clips.js` by `accept-behaviour.sh` (`CLIPS_JSON`); run through the script, not alone.
#[test]
#[ignore = "needs CLIPS_JSON from accept-behaviour.sh"]
fn clips_match_js() {
    let path = std::env::var("CLIPS_JSON").expect("CLIPS_JSON: run through accept-behaviour.sh");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let names = ["idle","walk","run","sit","loading","lieDown","sleep","wake","pawLeft","pawRight","pawBoth","spinFall","purr360","stretch","meow","roll","groom","nuzzle","stalk"];
    let c = clips();
    let mut worst = 0.0f64;
    for n in names {
        let id = ClipId::from_name(n).unwrap();
        for (i, row) in v[n].as_array().unwrap().iter().enumerate() {
            let p = c.pose(id, i as f64 / 60.0, -0.7);
            for (k, x) in row.as_array().unwrap().iter().enumerate() {
                let d = (p[k] - x.as_f64().unwrap()).abs();
                if d > 1e-9 { panic!("{n} t={i}/60 ch {k}: rust {} js {}", p[k], x); }
                worst = worst.max(d);
            }
        }
    }
    for s in 0..5 { for (i, row) in v["sits"][s].as_array().unwrap().iter().enumerate() {
        let p = c.sit_p(s, i as f64 / 60.0);
        for (k, x) in row.as_array().unwrap().iter().enumerate() { let d=(p[k]-x.as_f64().unwrap()).abs(); if d>1e-9 {panic!("sit{s} t={i} ch {k}: {} vs {}", p[k], x);} } } }
    let mut j = 0;
    for h in [0.0, 18.0, 40.0] { for i in (0..=60).step_by(3) {
        let p = c.stretch_at(i as f64 / 60.0, h);
        for (k, x) in v["stretchAt"][j].as_array().unwrap().iter().enumerate() { let d=(p[k]-x.as_f64().unwrap()).abs(); if d>1e-9 {panic!("stretchAt h{h} t={i} ch {k}");} } j+=1; } }
    for (s, kd) in [StretchKind::Arch, StretchKind::Back, StretchKind::Yawn].iter().enumerate() { for (i, row) in v["stretches"][s].as_array().unwrap().iter().enumerate() {
        let p = c.stretch_kind(*kd, i as f64 / 60.0);
        for (k, x) in row.as_array().unwrap().iter().enumerate() { let d=(p[k]-x.as_f64().unwrap()).abs(); if d>1e-9 {panic!("stretch{s} t={i} ch {k}: {} vs {}", p[k], x);} } } }
    eprintln!("worst delta {worst:e}");
}

// --------------------------------------------------------------------------------------------------- budget (C4.6)
use std::time::Instant;

/// `World::step` p50/p95 per cat with 8 cats, release build. Fails above 0.05 ms p95 per cat. Run with `--release
/// -- --ignored --nocapture`.
#[test]
#[ignore = "timing: run by accept-behaviour.sh in release"]
fn step_budget() {
    const CATS: usize = 8;
    const BUDGET_MS: f64 = 0.05;
    let mut w = World::new(7);
    w.apply(&HostCmd::Fast("b:0,0,1920,1080".into()), 1000.0);
    let extra: Vec<Value> = (0..CATS - 1).map(|i| {
        let coat = ["mochi", "calico", "kitsune"][i % 3];
        serde_json::json!({ "coat": coat, "mode": "roam", "scale": 0.85 })
    }).collect();
    let cfg = serde_json::json!({ "coat": "kitsune", "scale": 0.85, "sound": false, "yarnEnabled": true, "mode": "roam", "maxFps": 30, "extraCats": extra, "showOutline": true, "showShadow": true });
    w.apply(&HostCmd::Config { silent: true, config: cfg }, 1000.0);
    let mut now = 1000.0;
    let mut times = Vec::new();
    for i in 0..(30 * 40) {
        now += 1000.0 / 30.0;
        let t0 = Instant::now();
        let out = w.step(1.0 / 30.0, now);
        let dt = t0.elapsed().as_secs_f64() * 1000.0;
        std::hint::black_box(&out);
        if i >= 60 {
            times.push(dt);
        }
    }
    assert_eq!(w.probe().len(), CATS);
    times.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
    let p = |q: f64| times[((times.len() as f64 - 1.0) * q).round() as usize];
    let (p50, p95) = (p(0.5) / CATS as f64, p(0.95) / CATS as f64);
    println!("step per cat ({CATS} cats, {} steps): p50 {p50:.5} ms, p95 {p95:.5} ms (budget {BUDGET_MS} ms)", times.len());
    assert!(p95 <= BUDGET_MS, "World::step p95 {p95:.5} ms per cat is over the {BUDGET_MS} ms budget");
}
