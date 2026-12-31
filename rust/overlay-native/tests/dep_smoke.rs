//! One call into every crate phase 1 declares for the host (contract C4.7). Linux only, like the crate.
#![cfg(target_os = "linux")]

use smithay_client_toolkit::reexports::client::Proxy;
use std::io::Cursor;
use std::time::Duration;

#[test]
fn wlr_layer_shell_and_xdg_output_protocols_are_present() {
    use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_manager_v1::ZxdgOutputManagerV1;
    use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1;
    assert_eq!(ZwlrLayerShellV1::interface().name, "zwlr_layer_shell_v1");
    assert_eq!(ZxdgOutputManagerV1::interface().name, "zxdg_output_manager_v1");
}

#[test]
fn sctk_layer_flags_and_wayland_source_exist() {
    use smithay_client_toolkit::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer};
    let all = Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT;
    assert!(all.contains(Anchor::LEFT));
    assert_ne!(Layer::Overlay, Layer::Top);
    assert_ne!(KeyboardInteractivity::None, KeyboardInteractivity::OnDemand);
    // the shm pool the host fills (needs a compositor to build one, so name the type only)
    let _ = std::any::type_name::<smithay_client_toolkit::shm::slot::SlotPool>();
    let _ = std::any::type_name::<calloop_wayland_source::WaylandSource<()>>();
}

#[test]
fn calloop_runs_a_timer() {
    use calloop::timer::{TimeoutAction, Timer};
    let mut ev: calloop::EventLoop<u32> = calloop::EventLoop::try_new().expect("event loop");
    ev.handle().insert_source(Timer::from_duration(Duration::from_millis(1)), |_, _, n| { *n += 1; TimeoutAction::Drop }).expect("timer source");
    let mut n = 0;
    ev.dispatch(Some(Duration::from_millis(50)), &mut n).expect("dispatch");
    assert_eq!(n, 1);
}

#[test]
fn memfd_mmap_gives_a_writable_buffer() {
    use rustix::fs::{ftruncate, memfd_create, MemfdFlags};
    let fd = memfd_create("catpet-smoke", MemfdFlags::CLOEXEC).expect("memfd");
    ftruncate(&fd, 4096).expect("size");
    let mut map = unsafe { memmap2::MmapMut::map_mut(&fd) }.expect("mmap");
    map[0] = 0xAB;
    map[4095] = 0xCD;
    assert_eq!((map[0], map[4095]), (0xAB, 0xCD));
}

fn sound(name: &str) -> Vec<u8> {
    let p = format!("{}/../cat-engine/assets/sounds/{name}.mp3", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e} (run tools/golden/dump-assets.mjs)"))
}

/// The original MP3s must decode with rodio + symphonia; gapless trimming is on (loops must not click).
#[test]
fn rodio_decodes_an_original_mp3_gapless() {
    let bytes = sound("meow1");
    let dec = rodio::Decoder::builder().with_data(Cursor::new(bytes)).with_gapless(true).with_hint("mp3").build().expect("decode meow1.mp3");
    let samples = dec.count();
    assert!(samples > 2000, "decoded only {samples} samples");
}

#[test]
fn symphonia_reads_the_mp3_header_and_gapless_info() {
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    let mss = MediaSourceStream::new(Box::new(Cursor::new(sound("purr"))), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let fmt = FormatOptions { enable_gapless: true, ..Default::default() };
    let probed = symphonia::default::get_probe().format(&hint, mss, &fmt, &MetadataOptions::default()).expect("probe");
    let track = probed.format.default_track().expect("a track");
    assert_eq!(track.codec_params.sample_rate, Some(44100));
    assert!(track.codec_params.n_frames.is_some(), "no frame count (LAME header) for the gapless loop test");
}
