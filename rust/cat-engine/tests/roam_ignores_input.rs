//! A roaming cat ignores clicks and the scroll wheel; a following cat reacts; both hear the volume change.

use cat_engine::{HostCmd, World};
use serde_json::json;

const FRAME_MS: f64 = 1000.0 / 60.0;

/// Runs a world in `mode` for 2 s, sending each fast message once at 0.5 s; returns (states seen, one-shot sounds played).
fn run(mode: &str, msgs: &[&str]) -> (Vec<&'static str>, Vec<String>) {
    let mut w = World::new(7);
    let mut now = 1000.0;
    w.apply(&HostCmd::Resize { w: 1920.0, h: 1080.0, scale: 1.0 }, now);
    w.apply(&HostCmd::Config { silent: true, config: json!({ "mode": mode, "sound": true, "reactClicks": true, "reactScroll": true }) }, now);
    w.apply(&HostCmd::Fast("b:0,0,1920,1080".into()), now);
    w.apply(&HostCmd::Fast("m:960,540".into()), now);
    let (mut states, mut sounds) = (Vec::new(), Vec::new());
    for frame in 0..120 {
        now += FRAME_MS;
        if frame == 30 {
            for m in msgs {
                w.apply(&HostCmd::Fast((*m).into()), now);
            }
        }
        let out = w.step(FRAME_MS / 1000.0, now);
        sounds.extend(out.audio.one_shots.iter().map(|o| o.name.clone()));
        let s = w.probe()[0].state;
        if states.last() != Some(&s) {
            states.push(s);
        }
    }
    (states, sounds)
}

const SCROLL: [&str; 1] = ["w:0,240"];
const CLICK: [&str; 2] = ["d:0,960,540,0", "u:0,960,540"];

#[test]
fn roam_cat_ignores_scroll_follow_cat_rolls() {
    assert!(!run("roam", &SCROLL).0.contains(&"roll"), "a roaming cat must not roll on scroll");
    assert!(run("follow", &SCROLL).0.contains(&"roll"), "a following cat still rolls on scroll");
}

#[test]
fn roam_cat_ignores_click_follow_cat_swats() {
    let pats = |s: &[String]| s.iter().filter(|n| n.starts_with("pat")).count();
    assert_eq!(pats(&run("roam", &CLICK).1), 0, "a roaming cat must not swat on click");
    assert!(pats(&run("follow", &CLICK).1) > 0, "a following cat still swats on click");
}

#[test]
fn roam_and_follow_cats_both_meow_on_volume() {
    for mode in ["roam", "follow"] {
        let sounds = run(mode, &["v:1"]).1;
        assert!(sounds.iter().any(|n| n.starts_with("meow")), "{mode}: volume up should meow, got {sounds:?}");
    }
}
