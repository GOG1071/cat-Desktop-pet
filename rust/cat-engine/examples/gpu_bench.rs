//! Offscreen cost of the GPU path, driven by the real `World` (8 cats roaming, siamese + kitsune, mochi, calico, ragdoll,
//! galaxy, silvertabby, tuxedo as in plans/native-linux-renderer/baseline.md): every frame steps the world, records its items
//! into a vello scene and renders it into a 3840x2160 texture. Prints the CPU of the whole process (utime+stime from
//! /proc/self/stat, all threads, driver threads included) as % of one core over the window, ms per stage, peak RSS.
//!
//! `gpu_bench [--cats 8] [--secs 60] [--warm 5] [--fps 60] [--w 3840] [--h 2160] [--px 1.6] [--sync]`
//! `--sync` waits for the GPU after every frame (gives GPU ms, costs a little CPU); `--build-only` skips the GPU. No present:
//! the surface blit and the compositor are not in these numbers.

use cat_engine::render::gpu;
use cat_engine::render::gpu_target::GpuTarget;
use cat_engine::{HostCmd, World};
use std::time::{Duration, Instant};

fn arg<T: std::str::FromStr>(name: &str, def: T) -> T {
    let a: Vec<String> = std::env::args().collect();
    a.iter().position(|x| x == name).and_then(|i| a.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(def)
}
fn has(name: &str) -> bool {
    std::env::args().any(|x| x == name)
}

fn cpu_ticks() -> u64 {
    let s = std::fs::read_to_string("/proc/self/stat").expect("/proc/self/stat");
    let r: Vec<&str> = s[s.rfind(')').expect("stat") + 2..].split_whitespace().collect();
    r[11].parse::<u64>().expect("utime") + r[12].parse::<u64>().expect("stime")
}

/// (thread name, utime+stime ticks) of every thread of this process.
fn thread_ticks() -> std::collections::HashMap<String, u64> {
    let mut m = std::collections::HashMap::new();
    for e in std::fs::read_dir("/proc/self/task").into_iter().flatten().flatten() {
        let Ok(s) = std::fs::read_to_string(e.path().join("stat")) else { continue };
        let (Some(a), Some(b)) = (s.find('('), s.rfind(')')) else { continue };
        let r: Vec<&str> = s[b + 2..].split_whitespace().collect();
        let t = r[11].parse::<u64>().unwrap_or(0) + r[12].parse::<u64>().unwrap_or(0);
        *m.entry(format!("{}#{}", &s[a + 1..b], e.file_name().to_string_lossy())).or_insert(0) += t;
    }
    m
}

fn status_kb(key: &str) -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn pct(v: &mut [f64], q: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
    if v.is_empty() { 0.0 } else { v[((v.len() - 1) as f64 * q).round() as usize] }
}

fn main() {
    let (cats, secs, warm, fps): (usize, f64, f64, f64) = (arg("--cats", 8), arg("--secs", 60.0), arg("--warm", 5.0), arg("--fps", 60.0));
    let (w, h, px): (u32, u32, f64) = (arg("--w", 3840), arg("--h", 2160), arg("--px", 1.6));
    let (sync, build_only) = (has("--sync"), has("--build-only"));
    let t_init = Instant::now();
    let mut target = if build_only { None } else { Some(GpuTarget::new().expect("gpu")) };
    let init_ms = t_init.elapsed().as_secs_f64() * 1e3;
    if let Some(t) = &target {
        eprintln!("adapter: {}", t.adapter);
    }
    let tex = target.as_ref().map(|t| t.texture(w, h));
    let mut first_ms = 0.0;

    let mut world = World::new(7);
    world.apply(&HostCmd::Resize { w: w as f64, h: h as f64, scale: 1.0 }, 1000.0);
    let coats = ["kitsune", "mochi", "calico", "ragdoll", "galaxy", "silvertabby", "tuxedo"];
    let extra: Vec<_> = (0..cats.saturating_sub(1)).map(|i| serde_json::json!({ "coat": coats[i % coats.len()], "mode": "roam", "scale": px })).collect();
    let cfg = serde_json::json!({ "coat": "siamese", "scale": px, "sound": false, "yarnEnabled": true, "mode": "roam", "maxFps": 60, "extraCats": extra, "showOutline": true, "showShadow": true });
    world.apply(&HostCmd::Config { silent: true, config: cfg }, 1000.0);

    let period = Duration::from_secs_f64(1.0 / fps);
    let start = Instant::now();
    let (mut step, mut build, mut rend, mut wait, mut total) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut t0_cpu, mut t0_wall, mut frames, mut late, mut k) = (0u64, Instant::now(), 0usize, 0usize, 0u32);
    let (mut last, mut same, mut tot_cats, mut chg) = (std::collections::HashMap::<String, cat_engine::Pose>::new(), 0usize, 0usize, std::collections::BTreeMap::<String, usize>::new());
    let mut th0 = std::collections::HashMap::new();
    let mut scene = vello::Scene::new();
    let mut now_ms = 1000.0;
    loop {
        let deadline = start + period * k;
        let now = Instant::now();
        if now < deadline {
            std::thread::sleep(deadline - now);
        } else if now - deadline > period {
            late += 1;
        }
        let el = start.elapsed().as_secs_f64();
        if el > warm + secs {
            break;
        }
        if t0_cpu == 0 && el >= warm {
            (t0_cpu, t0_wall, frames, late) = (cpu_ticks(), Instant::now(), 0, 0);
            th0 = thread_ticks();
        }
        let f0 = Instant::now();
        now_ms += 1000.0 / fps;
        let out = world.step(1.0 / fps, now_ms);
        let f1 = Instant::now();
        if t0_cpu != 0 {
            for it in &out.frame.items {
                if let cat_engine::Item::Cat(p, o) = it {
                    let e = last.entry(o.coat.clone()).or_insert_with(|| p.clone());
                    tot_cats += 1;
                    if e == p { same += 1; } else {
                        let ser = |q: &cat_engine::Pose| serde_json::to_value(q).unwrap();
                        let (a, b) = (ser(e), ser(p));
                        for (k, v) in a.as_object().unwrap() { if b[k] != *v { *chg.entry(k.clone()).or_insert(0usize) += 1; } }
                    }
                    *e = p.clone();
                }
            }
        }
        scene.reset();
        for it in &out.frame.items {
            gpu::draw_item(&mut scene, it, (0.0, 0.0), 1.0);
        }
        if let Some(t) = &out.frame.toast {
            gpu::draw_toast(&mut scene, t, now_ms, w as f64, h as f64, (0.0, 0.0), 1.0);
        }
        let f2 = Instant::now();
        if let (Some(t), Some((_, view))) = (target.as_mut(), tex.as_ref()) {
            t.render(&scene, view, w, h).expect("render");
            if k == 0 {
                t.wait();
                first_ms = start.elapsed().as_secs_f64() * 1e3;
            }
            let f3 = Instant::now();
            if sync {
                t.wait();
            } else {
                t.throttle(2);
            }
            if t0_cpu != 0 {
                rend.push((f3 - f2).as_secs_f64() * 1e3);
                wait.push(f3.elapsed().as_secs_f64() * 1e3);
            }
        }
        if t0_cpu != 0 {
            step.push((f1 - f0).as_secs_f64() * 1e3);
            build.push((f2 - f1).as_secs_f64() * 1e3);
            total.push(f0.elapsed().as_secs_f64() * 1e3);
            frames += 1;
        }
        k += 1;
    }
    println!("  GpuTarget::new (device + vello pipelines) {init_ms:.0} ms; first frame (render + wait) {first_ms:.0} ms");
    let (cpu, wall) = (cpu_ticks() - t0_cpu, t0_wall.elapsed().as_secs_f64());
    println!(
        "gpu_bench world cats={cats} {w}x{h} px={px} fps={fps} sync={sync} build_only={build_only}: {frames} frames ({:.1} fps, {late} late) CPU={:.1}% of one core over {wall:.0}s",
        frames as f64 / wall,
        cpu as f64 / 100.0 / wall * 100.0
    );
    println!("  World::step            p50 {:.3} ms p95 {:.3} ms", pct(&mut step.clone(), 0.5), pct(&mut step, 0.95));
    println!("  scene build            p50 {:.3} ms p95 {:.3} ms  (all items, geometry + vello encode)", pct(&mut build.clone(), 0.5), pct(&mut build, 0.95));
    if !rend.is_empty() {
        println!("  render_to_texture call p50 {:.3} ms p95 {:.3} ms", pct(&mut rend.clone(), 0.5), pct(&mut rend, 0.95));
        println!("  wait after submit      p50 {:.3} ms p95 {:.3} ms  ({})", pct(&mut wait.clone(), 0.5), pct(&mut wait, 0.95), if sync { "full GPU wait: GPU frame time" } else { "in-flight throttle" });
    }
    println!("  frame total            p50 {:.3} ms p95 {:.3} ms", pct(&mut total.clone(), 0.5), pct(&mut total, 0.95));
    let mut th: Vec<(String, f64)> = thread_ticks().into_iter().map(|(n, t)| { let d = t.saturating_sub(th0.get(&n).copied().unwrap_or(0)); (n, d as f64 / 100.0 / wall * 100.0) }).filter(|x| x.1 >= 0.5).collect();
    th.sort_by(|a, b| b.1.partial_cmp(&a.1).expect("finite"));
    println!("  threads (% of one core): {}", th.iter().map(|(n, p)| format!("{n} {p:.1}")).collect::<Vec<_>>().join(", "));
    println!("  pose identical to previous frame: {same}/{tot_cats}; changed parts: {chg:?}");
    println!("  RSS {:.0} MB (peak {:.0} MB)", status_kb("VmRSS:") as f64 / 1024.0, status_kb("VmHWM:") as f64 / 1024.0);
}
