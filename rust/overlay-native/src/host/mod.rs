//! The Wayland host: connect, bind, run the calloop loop. Contract C1 (plans/native-linux-renderer/contract.md).

mod draw;
mod gpu;
mod handlers;
mod pointer;
mod replay;
mod state;

use crate::audio::Audio;
use crate::compose::{DamageRing, PixFmt};
use crate::engine::{CatEngine, Engine, StubEngine};
use crate::protocol::{check_globals, check_interfaces, EXIT_NO_CONNECT};
use calloop::{channel, timer::{TimeoutAction, Timer}, EventLoop};
use calloop_wayland_source::WaylandSource;
use cat_engine::World;
use smithay_client_toolkit::{
    compositor::CompositorState,
    output::OutputState,
    seat::SeatState,
    reexports::client::{globals::registry_queue_init, Connection},
    registry::RegistryState,
    shell::wlr_layer::LayerShell,
    shm::Shm,
};
use state::{log, Host, R_TIMEOUT};
use std::io::BufRead;
use std::time::Instant;

/// Runs the host to its exit code (0 normal; 10, 11, 12 per C1).
pub fn run() -> i32 {
    if let Ok(code) = std::env::var("CATPET_TEST_EXIT") {
        log(&format!("overlay: CATPET_TEST_EXIT={code}"));
        return code.parse().unwrap_or(1);
    }
    let (seed, frozen_ms) = test_clock();
    let stub = std::env::var("CATPET_TEST_STUB_ENGINE").is_ok_and(|v| v == "1");
    let want_gpu = want_gpu(stub);
    let engine: Box<dyn Engine> = if stub {
        log("overlay: CATPET_TEST_STUB_ENGINE=1 (test only): drawing the stub engine");
        Box::new(StubEngine::new())
    } else {
        Box::new(CatEngine(World::new(seed)))
    };
    let audio = match Audio::load() {
        Ok(a) => Some(a),
        Err(e) => {
            log(&format!("overlay: sounds not decoded ({e}); running without sound"));
            None
        }
    };

    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            log(&format!("overlay: cannot connect to the Wayland display: {e}"));
            return EXIT_NO_CONNECT;
        }
    };
    let (globals, mut queue) = match registry_queue_init::<Host>(&conn) {
        Ok(v) => v,
        Err(e) => {
            log(&format!("overlay: Wayland registry failed: {e}"));
            return EXIT_NO_CONNECT;
        }
    };
    let qh = queue.handle();
    let interfaces: Vec<String> = globals.contents().with_list(|l| l.iter().map(|g| g.interface.clone()).collect());
    let names: Vec<&str> = interfaces.iter().map(|s| s.as_str()).collect();
    if let Err(e) = check_interfaces(&names) {
        log(&format!("overlay: {}", e.msg));
        return e.code;
    }
    let bound = (|| {
        Some((CompositorState::bind(&globals, &qh).ok()?, LayerShell::bind(&globals, &qh).ok()?, Shm::bind(&globals, &qh).ok()?))
    })();
    let Some((compositor, layer_shell, shm)) = bound else {
        log("overlay: binding wl_compositor, layer shell or wl_shm failed");
        return EXIT_NO_CONNECT;
    };

    let mut event_loop: EventLoop<'static, Host> = match EventLoop::try_new() {
        Ok(l) => l,
        Err(e) => {
            log(&format!("overlay: event loop: {e}"));
            return 1;
        }
    };
    let handle = event_loop.handle();
    let mut host = Host {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        pointer: None,
        pointer_pos: (0.0, 0.0),
        held_buttons: Vec::new(),
        origin: (0, 0),
        compositor,
        layer_shell,
        shm,
        conn: conn.clone(),
        want_gpu,
        gpu: None,
        qh: qh.clone(),
        handle: handle.clone(),
        engine,
        audio,
        fmt: PixFmt::Argb8888,
        start: Instant::now(),
        frozen_ms,
        replay: replay::from_env(),
        surf: None,
        visible: true,
        want_output: None,
        placed_output: None,
        yarn: Vec::new(),
        max_fps: 30,
        exit: None,
        ready_sent: false,
        pool: None,
        bufs: Vec::new(),
        ring: DamageRing::new(0, 0),
        prev_dirty: Vec::new(),
        scratch: Vec::new(),
        frame_pending: false,
        last_draw: None,
        last_step: None,
        fallback_at: None,
        next_draw_at: None,
        fallback_timeouts: 0,
        last_remap: None,
        timer: None,
    };
    // Formats and outputs arrive after the binds.
    if let Err(e) = queue.roundtrip(&mut host) {
        log(&format!("overlay: Wayland roundtrip failed: {e}"));
        return EXIT_NO_CONNECT;
    }
    match check_globals(&names, host.shm.formats()) {
        Ok(f) => {
            host.fmt = f;
            log(&format!("overlay: shm format {f:?}"));
        }
        Err(e) => {
            log(&format!("overlay: {}", e.msg));
            return e.code;
        }
    }

    let (tx, rx) = channel::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let wired = handle
        .insert_source(rx, |ev, _, host| match ev {
            channel::Event::Msg(line) => host.handle_line(&line),
            channel::Event::Closed => host.exit = Some(0),
        })
        .is_ok()
        && handle
            .insert_source(Timer::from_duration(R_TIMEOUT), |_, _, host| {
                host.place_default();
                TimeoutAction::Drop
            })
            .is_ok()
        && WaylandSource::new(conn.clone(), queue).insert(handle.clone()).is_ok();
    if !wired {
        log("overlay: cannot register event sources");
        return 1;
    }

    while host.exit.is_none() {
        if let Err(e) = event_loop.dispatch(None, &mut host) {
            log(&format!("overlay: event loop failed: {e}"));
            return 1;
        }
    }
    host.exit.unwrap_or(0)
}

/// `CATPET_RENDERER=cpu` forces the tiny-skia + wl_shm path; `auto` (the default) and `gpu` try the GPU path first and fall back
/// to the CPU path, logging why, when Vulkan or the surface cannot be set up. The stub engine only draws on the CPU path.
fn want_gpu(stub: bool) -> bool {
    if stub {
        log("overlay: stub engine: CPU renderer");
        return false;
    }
    match std::env::var("CATPET_RENDERER").as_deref() {
        Ok("cpu") => {
            log("overlay: CATPET_RENDERER=cpu: CPU renderer (tiny-skia + wl_shm)");
            false
        }
        Ok("auto") | Ok("gpu") | Err(_) => true,
        Ok(other) => {
            log(&format!("overlay: CATPET_RENDERER={other} is not cpu|auto|gpu, using auto"));
            true
        }
    }
}

/// `CATPET_TEST_CLOCK=<ms>:<seed>`, read once; logged when set.
fn test_clock() -> (u64, Option<f64>) {
    let Ok(v) = std::env::var("CATPET_TEST_CLOCK") else { return (rand_seed(), None) };
    log(&format!("overlay: CATPET_TEST_CLOCK={v}"));
    match v.split_once(':').and_then(|(ms, seed)| Some((ms.parse::<f64>().ok()?, seed.parse::<u64>().ok()?))) {
        Some((ms, seed)) => (seed, Some(ms)),
        None => {
            log("overlay: CATPET_TEST_CLOCK is not <ms>:<seed>, ignored");
            (rand_seed(), None)
        }
    }
}

fn rand_seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
}
