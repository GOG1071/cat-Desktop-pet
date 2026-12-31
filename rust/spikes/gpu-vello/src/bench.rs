//! `bench`: N cats at W x H, fixed fps, offscreen. Prints per-frame CPU split and the process CPU (utime+stime from
//! /proc/self/stat over the window, all threads, driver threads included) as % of one core.

use crate::{flag, has};
use gpu_vello_spike::{demo, gpu::{aa_from, Gpu}, render};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use vello::util::RenderContext;
use vello::wgpu;
use vello::Scene;

fn cpu_ticks() -> u64 {
    let s = std::fs::read_to_string("/proc/self/stat").unwrap();
    let r: Vec<&str> = s[s.rfind(')').unwrap() + 2..].split_whitespace().collect();
    r[11].parse::<u64>().unwrap() + r[12].parse::<u64>().unwrap()
}

fn pct(v: &mut Vec<f64>, q: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * q).round() as usize]
}

pub fn run(args: &[String]) {
    let (w, h): (u32, u32) = (flag(args, "--w", 3840), flag(args, "--h", 2160));
    let (cats, fps, secs, warm): (usize, f64, f64, f64) = (flag(args, "--cats", 8), flag(args, "--fps", 60.0), flag(args, "--secs", 60.0), flag(args, "--warm", 5.0));
    let px: f64 = flag(args, "--px", 1.6);
    let aa = aa_from(&flag(args, "--aa", "area".to_string()));
    let sync = has(args, "--sync");
    let build_only = has(args, "--build-only");
    let mut gpu = Gpu::new(RenderContext::new(), None, aa);
    let (tex, view) = gpu.target(w, h);
    let m = demo::manifest();
    let poses = demo::poses(&m);
    let mut scene = Scene::new();
    let hz = unsafe { libc_clk() };
    let in_flight = Arc::new(AtomicUsize::new(0));
    let period = Duration::from_secs_f64(1.0 / fps);
    let start = Instant::now();
    let (mut build, mut rend, mut wait, mut total) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut t0_cpu, mut t0_wall, mut frames, mut late) = (0u64, Instant::now(), 0usize, 0usize);
    let mut k = 0u64;
    loop {
        let deadline = start + period * k as u32;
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
            t0_cpu = cpu_ticks();
            t0_wall = Instant::now();
            frames = 0;
            late = 0;
        }
        let f0 = Instant::now();
        scene.reset();
        for it in demo::cats(&poses, cats, w as f64, h as f64, px, el) {
            render::draw_item(&mut scene, &it, (0.0, 0.0), 1.0);
        }
        let f1 = Instant::now();
        if !build_only {
            gpu.render(&scene, &view, w, h);
            let f2 = Instant::now();
            if sync {
                gpu.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
            } else {
                // at most 2 frames in flight, like a swap chain
                in_flight.fetch_add(1, Ordering::SeqCst);
                let c = in_flight.clone();
                gpu.queue().on_submitted_work_done(move || {
                    c.fetch_sub(1, Ordering::SeqCst);
                });
                let _ = gpu.device().poll(wgpu::PollType::Poll);
                while in_flight.load(Ordering::SeqCst) > 2 {
                    let _ = gpu.device().poll(wgpu::PollType::wait_indefinitely());
                }
            }
            let f3 = Instant::now();
            if t0_cpu != 0 {
                rend.push((f2 - f1).as_secs_f64() * 1e3);
                wait.push((f3 - f2).as_secs_f64() * 1e3);
            }
        }
        if t0_cpu != 0 {
            build.push((f1 - f0).as_secs_f64() * 1e3);
            total.push(f0.elapsed().as_secs_f64() * 1e3);
            frames += 1;
        }
        k += 1;
    }
    let (cpu, wall) = (cpu_ticks() - t0_cpu, t0_wall.elapsed().as_secs_f64());
    let cpu_pct = cpu as f64 / hz / wall * 100.0;
    println!(
        "bench cats={cats} {w}x{h} px={px} fps={fps} aa={aa:?} sync={sync} build_only={build_only}: frames={frames} ({:.1} fps, {late} late) CPU={cpu_pct:.1}% of one core over {wall:.0}s",
        frames as f64 / wall
    );
    println!("  scene build (geometry+vello encode): p50 {:.2} ms p95 {:.2} ms", pct(&mut build.clone(), 0.5), pct(&mut build, 0.95));
    if !rend.is_empty() {
        println!("  render_to_texture call (resolve+encode+submit): p50 {:.2} ms p95 {:.2} ms", pct(&mut rend.clone(), 0.5), pct(&mut rend, 0.95));
        println!("  wait after submit ({}): p50 {:.2} ms p95 {:.2} ms", if sync { "full GPU wait = GPU frame time + launch" } else { "in-flight throttle" }, pct(&mut wait.clone(), 0.5), pct(&mut wait, 0.95));
    }
    println!("  frame total: p50 {:.2} ms p95 {:.2} ms", pct(&mut total.clone(), 0.5), pct(&mut total, 0.95));
    drop(tex);
}

/// `sysconf(_SC_CLK_TCK)` without a libc dependency: Linux fixes it at 100 for /proc/<pid>/stat.
unsafe fn libc_clk() -> f64 {
    100.0
}
