//! Display-list record bench (the Android canvas path's Rust cost): `record_item` of the 8 golden poses and coats at the
//! phone's geometry (cat scale 0.5, 1.5 buffer px per CSS px), the list reused like `Engine::record` does. One JSON line
//! per case. `BENCH_ROUNDS` (default 200) sets the rounds. Run: `nice cargo run --release --example record_bench`.

use cat_engine::render::dlist::{record_item, DisplayList};
use cat_engine::{DrawOpts, Item, Pose, Rect, CAT_BOX};
use serde_json::{json, Value};
use std::time::Instant;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Counts heap allocations and bytes: bionic's scudo makes each one far dearer than glibc's, so the count is the host proxy for the phone.
struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(l.size(), Relaxed);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(n, Relaxed);
        System.realloc(p, l, n)
    }
}
#[global_allocator]
static A: Counting = Counting;

const MANIFEST: &[u8] = include_bytes!("../../../rust/cat-engine/tests/golden/manifest.json");
const COATS: [&str; 8] = ["siamese", "kitsune", "mochi", "calico", "ragdoll", "galaxy", "silvertabby", "tuxedo"];

fn main() {
    let m: Value = serde_json::from_slice(MANIFEST).expect("manifest json");
    let names = ["stand", "walk", "sit1", "sit3", "lieDown", "stand@yaw90", "walk@yaw180", "stretch"];
    let rounds: usize = std::env::var("BENCH_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
    if std::env::var("BENCH_SCALAR").is_ok() {
        cat_engine::render::dlist::force_scalar(true); // the phone's path
    }
    let (cs, k) = (0.5f64, 1.5f64);
    let (w, h) = ((CAT_BOX[2] - CAT_BOX[0]) * cs * k, (CAT_BOX[3] - CAT_BOX[1]) * cs * k);
    let mut dl = DisplayList::new();
    let (mut all, mut floats) = (Vec::new(), 0usize);
    for (i, n) in names.iter().enumerate() {
        let pose: Pose = serde_json::from_value(m["poses"][*n].clone()).expect("pose json");
        let o = DrawOpts {
            x: -CAT_BOX[0] * cs,
            y: -CAT_BOX[1] * cs,
            view: Rect { x0: 0.0, y0: 0.0, x1: w / k, y1: h / k },
            coat: COATS[i % COATS.len()].to_string(),
            scale: cs,
            px: cs * k,
            outline: true,
            shadow: true,
            bones: false,
            fx: true,
        };
        let it = Item::Cat(pose, o);
        for _ in 0..10 {
            record_item(&mut dl, &it, (0.0, 0.0), k);
        }
        let mut ms = Vec::with_capacity(rounds);
        let (a0, b0) = (ALLOCS.load(Relaxed), BYTES.load(Relaxed));
        record_item(&mut dl, &it, (0.0, 0.0), k);
        let (allocs, bytes) = (ALLOCS.load(Relaxed) - a0, BYTES.load(Relaxed) - b0);
        for _ in 0..rounds {
            let t = Instant::now();
            record_item(&mut dl, &it, (0.0, 0.0), k);
            ms.push(t.elapsed().as_secs_f64() * 1e3);
        }
        ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let (p50, p95) = (ms[ms.len() / 2], ms[(ms.len() - 1) * 95 / 100]);
        floats += dl.data().len();
        // FNV-1a over the list's float bits: equal across CPUs (AVX2 vs NEON) means the melt loops agree bit for bit
        let hash = dl.data().iter().fold(0xcbf29ce484222325u64, |h, v| (h ^ v.to_bits() as u64).wrapping_mul(0x100000001b3));
        println!("{}", json!({"pose": n, "coat": COATS[i % COATS.len()], "floats": dl.data().len(), "hash": format!("{hash:016x}"), "allocs": allocs, "bytes": bytes, "p50_ms": p50, "p95_ms": p95}));
        all.push(p50);
    }
    println!("{}", json!({"case": "record_mean_of_p50", "ms": all.iter().sum::<f64>() / all.len() as f64, "floats_mean": floats / names.len()}));
}
