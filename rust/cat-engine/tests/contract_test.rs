//! The contract and the reference data are checked against their own hashes (contract C3, C4.5), so a hand edit, a
//! half-regenerated dump or a changed contract turns this red. Blocking by design.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use cat_engine::{Pose, CAT_BOX};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn read(p: &Path) -> Vec<u8> {
    fs::read(p).unwrap_or_else(|e| panic!("{}: {e} (run bash tools/golden/accept-phase1.sh, or the tools/golden script that writes it)", p.display()))
}
fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}
fn json(p: &Path) -> Value {
    serde_json::from_slice(&read(p)).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// A JSON dump carries `"sha256": "<hash>"` of its own bytes taken with that field set to 64 zeros.
fn assert_self_hashed(p: &Path) -> Value {
    let text = String::from_utf8(read(p)).unwrap();
    let key = "\"sha256\": \"";
    let at = text.find(key).unwrap_or_else(|| panic!("{}: no sha256 field", p.display())) + key.len();
    let stored = &text[at..at + 64];
    let zeroed = format!("{}{}{}", &text[..at], "0".repeat(64), &text[at + 64..]);
    assert_eq!(stored, sha(zeroed.as_bytes()), "{} was edited by hand: its own sha256 no longer matches (regenerate with tools/golden/dump-assets.mjs)", p.display());
    serde_json::from_str(&text).unwrap()
}

#[test]
fn coats_dump_is_intact_and_complete() {
    let v = assert_self_hashed(&root().join("assets/coats.json"));
    let coats = v["coats"].as_object().expect("coats object");
    assert_eq!(v["count"].as_u64(), Some(22));
    assert_eq!(coats.len(), 22, "the JS has 22 coats");
    for (name, c) in coats {
        assert!(c["fur"].is_string(), "coat {name} has no fur colour");
    }
}

#[test]
fn sound_dump_is_intact_and_every_mp3_matches_its_hash() {
    let dir = root().join("assets/sounds");
    let v = assert_self_hashed(&dir.join("loops.json"));
    let files = v["files"].as_object().expect("files");
    assert_eq!(files.len(), 14, "the JS packs 14 sounds");
    for (name, f) in files {
        let bytes = read(&dir.join(format!("{name}.mp3")));
        assert_eq!(f["sha256"].as_str().unwrap(), sha(&bytes), "{name}.mp3 differs from the dumped original");
        assert_eq!(f["bytes"].as_u64().unwrap() as usize, bytes.len());
    }
    let loops = v["loops"].as_object().expect("loops");
    for n in ["roll", "purr", "sleep"] {
        assert!(files.contains_key(n) && loops.contains_key(n), "loop {n} missing");
    }
}

fn manifest_files(dir: &Path, manifest: &Value, key: &str) -> BTreeSet<String> {
    let entries = manifest[key].as_array().unwrap_or_else(|| panic!("{key}"));
    let mut seen = BTreeSet::new();
    for e in entries {
        let f = e["file"].as_str().unwrap();
        assert_eq!(e["sha256"].as_str().unwrap(), sha(&read(&dir.join(f))), "{f} differs from its manifest hash");
        assert!(seen.insert(f.to_string()), "{f} listed twice");
    }
    seen
}

fn walk(dir: &Path, base: &Path, out: &mut BTreeSet<String>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == "toast") {
                continue; // captured from real WebKit by capture-toast.sh, hashed in toast/toast.json
            }
            walk(&p, base, out);
        } else if p.extension().is_some_and(|x| x == "png") {
            out.insert(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

#[test]
fn golden_images_match_the_manifest_both_ways() {
    let dir = root().join("tests/golden");
    let m = json(&dir.join("manifest.json"));
    let listed = manifest_files(&dir, &m, "entries");
    assert_eq!(m["count"].as_u64().unwrap() as usize, listed.len());
    let mut on_disk = BTreeSet::new();
    walk(&dir, &dir, &mut on_disk);
    assert_eq!(listed, on_disk, "a golden file is not in the manifest, or the other way round");
    // the plan's matrix: 22 coats x 12 poses x 3 px x outline/shadow off+on, plus yarn, ripple and whole-frame images
    let kinds = |k: &str| m["entries"].as_array().unwrap().iter().filter(|e| e["kind"] == k).count();
    assert!(kinds("cat") >= 22 * 12 * 3 * 2, "cat goldens: {}", kinds("cat"));
    assert_eq!(kinds("yarn"), 4 * 2 * 2 * 2, "4 spins x tail/no tail x px 1,2 x outline+shadow off/on");
    assert_eq!(kinds("ripple"), 6);
    assert_eq!(kinds("frame"), 2);
}

/// JSON equality where 25 and 25.0 are the same number (JS prints whole doubles without a point).
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

/// `Pose` must mirror pose.js: a pose recorded from the JS reads in and writes back with no field lost or invented.
#[test]
fn pose_mirrors_the_js_pose_schema() {
    let m = json(&root().join("tests/golden/manifest.json"));
    let poses = m["poses"].as_object().expect("poses");
    assert!(poses.len() >= 13, "poses: {}", poses.len());
    for (name, js) in poses {
        let pose: Pose = serde_json::from_value(js.clone()).unwrap_or_else(|e| panic!("pose {name}: {e}"));
        assert!(same(&serde_json::to_value(&pose).unwrap(), js), "pose {name} does not survive a Rust round trip: a JS field is missing from Pose or invented in it");
    }
    let rest: Pose = serde_json::from_value(poses["@rest"].clone()).unwrap();
    assert_eq!(Pose::rest(), rest, "Pose::rest() differs from pose.js rest()");
}

#[test]
fn behaviour_traces_match_their_manifest() {
    let dir = root().join("tests/traces");
    let m = json(&dir.join("manifest.json"));
    let sc = m["scenarios"].as_object().unwrap();
    assert_eq!(sc.len(), 6, "follow, roam, social, yarn, drag, toast_sound");
    let mut runs = 0;
    for (name, s) in sc {
        let bytes = read(&dir.join(s["file"].as_str().unwrap()));
        assert_eq!(s["sha256"].as_str().unwrap(), sha(&bytes), "trace {name} was edited");
        let t: Value = serde_json::from_slice(&bytes).unwrap();
        let r = t["runs"].as_array().unwrap();
        assert_eq!(r.len() as u64, s["runs"].as_u64().unwrap());
        for run in r {
            assert_eq!(run["frames"], 600, "10 s at 60 Hz");
            assert!(run["transitions"].as_array().unwrap().len() >= 2, "a run with no state change proves nothing: {name}");
        }
        runs += r.len();
    }
    assert_eq!(runs, 120, "6 scenarios x 20 seeds");
}

/// CAT_BOX is the measured extent plus 4 px, never below the JS catBox (C4.5); the dump and the constant must agree.
#[test]
fn cat_box_covers_the_measured_extents() {
    let e = json(&root().join("tests/golden/extents.json"));
    let m = &e["measured"];
    let margin = e["margin"].as_f64().unwrap();
    let measured = [m["x0"].as_f64().unwrap() - margin, m["y0"].as_f64().unwrap() - margin, m["x1"].as_f64().unwrap() + margin, m["y1"].as_f64().unwrap() + margin];
    assert!(e["renders"].as_u64().unwrap() > 20_000, "too few renders to trust the extents");
    assert!(CAT_BOX[0] <= measured[0] && CAT_BOX[1] <= measured[1] && CAT_BOX[2] >= measured[2] && CAT_BOX[3] >= measured[3],
        "CAT_BOX {CAT_BOX:?} does not contain the measured box {measured:?} (+{margin})");
    let js: Vec<f64> = e["js_cat_box"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert!(CAT_BOX[0] <= js[0] && CAT_BOX[1] <= js[1] && CAT_BOX[2] >= js[2] && CAT_BOX[3] >= js[3], "CAT_BOX is smaller than the JS catBox");
    let file: Vec<f64> = e["cat_box"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert_eq!(CAT_BOX.to_vec(), file, "contract.rs CAT_BOX and extents.json cat_box differ: rerun tools/golden/extents.mjs and copy cat_box");
}

/// The toast golden comes from the real WebKit page; its two images are hashed in toast.json.
#[test]
fn toast_golden_matches_its_record() {
    let dir = root().join("tests/golden/toast");
    let t = json(&dir.join("toast.json"));
    for (f, h) in t["files"].as_object().unwrap() {
        assert_eq!(h.as_str().unwrap(), sha(&read(&dir.join(f))), "{f} was edited or recaptured without toast.json");
    }
    assert!(t["fc_match_system_ui"].as_str().is_some_and(|s| !s.is_empty()), "the font the capture used is not recorded");
    assert_eq!(t["text"], "Renderer: Native");
}

/// The contract is frozen at the end of phase 1 (plans/native-linux-renderer/contract.md, `## Freeze`). A lane that edits
/// `contract.rs` or `contract.md` goes red here and sends the Owner a change request; only the Owner re-pins, in the same
/// commit as the change. These two pins are the whole freeze: nothing else enforces it.
const FROZEN_CONTRACT_MD_SHA256: &str = "73b4f93ef7e877e3785e34a812e41f3b19278aca7fa163c0cc29e899f7761487";
const FROZEN_CONTRACT_RS_SHA256: &str = "b60d6f0952a0b85f47508aa28fe046952e9d208cb0e2be91533bd51b19c4d0ca";

#[test]
fn contract_is_frozen() {
    let md = root().join("../../plans/native-linux-renderer/contract.md");
    assert_eq!(sha(&read(&md)), FROZEN_CONTRACT_MD_SHA256, "contract.md changed after the freeze: send the Owner a change request");
    assert_eq!(sha(&read(&root().join("src/contract.rs"))), FROZEN_CONTRACT_RS_SHA256, "contract.rs changed after the freeze: send the Owner a change request");
}
