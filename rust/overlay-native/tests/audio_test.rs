//! Audio: decode counts against the LAME `Info` header, the loop start and seam, and the envelope curves of
//! `pet-app.js:401-533`. No audio device is needed: the mixer renders into a buffer.
#![cfg(target_os = "linux")]

use cat_engine::{AudioFrame, LoopState, OneShot};
use overlay_native::audio::decode::{decode_mp3, Sounds, MP3S};
use overlay_native::audio::mix::{Kind, Mixer};

const SR: u32 = 44100;

/// Frame count, encoder delay and padding straight from the LAME `Info`/`Xing` header (independent of symphonia).
fn lame_header(bytes: &[u8]) -> (u64, u64, u64) {
    let at = bytes.windows(4).take(400).position(|w| w == b"Info" || w == b"Xing").expect("Info/Xing tag");
    let be32 = |o: usize| u32::from_be_bytes(bytes[at + o..at + o + 4].try_into().unwrap()) as u64;
    assert_eq!(be32(4) & 1, 1, "frame-count flag");
    let d = &bytes[at + 141..at + 144];
    let (delay, pad) = (((d[0] as u64) << 4) | (d[1] as u64 >> 4), (((d[1] & 0xF) as u64) << 8) | d[2] as u64);
    (be32(8), delay, pad)
}

#[test]
fn decoded_count_equals_the_lame_header_count_after_delay_and_padding() {
    for (name, bytes) in MP3S {
        let (frames, delay, pad) = lame_header(bytes);
        let pcm = decode_mp3(bytes).unwrap();
        let expect = frames * 1152 - delay - pad;
        assert_eq!(pcm.frames() as u64, expect, "{name}: header says {frames} frames, delay {delay}, padding {pad}");
    }
}

fn mixer() -> Mixer {
    Mixer::new(Sounds::load().expect("sounds"), SR)
}

fn frame(loops: Vec<LoopState>, one_shots: Vec<OneShot>) -> AudioFrame {
    AudioFrame { enabled: true, master_gain: 1.0, loops, one_shots, stop_one_shots: vec![], hush: false }
}

fn purr(on: bool, fade_in_s: f64, fade_out_s: f64) -> LoopState {
    LoopState { name: "purr".into(), on, rate: 1.0, gain: 0.8, fade_in_s, fade_out_s }
}

fn render(m: &mut Mixer, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames * 2];
    m.render(&mut out);
    out.chunks_exact(2).map(|f| f[0]).collect()
}

#[test]
fn loop_starts_at_loop_start_and_wraps_sample_exact() {
    let s = Sounds::load().unwrap();
    let pcm = s.pcm["purr"].clone();
    let (a, len) = s.loops["purr"];
    let (start, end) = ((a * SR as f64).round() as usize, ((a + len) * SR as f64).round() as usize);
    let mut m = Mixer::new(s, SR);
    // fade_in 0 clamps to one frame, so the gain is the target almost at once; compare after the ramp
    m.apply(&frame(vec![purr(true, 0.0, 0.2)], vec![]));
    let out = render(&mut m, (end - start) + 64);
    let g = 0.8;
    for k in [10usize, 100, 1000, end - start - 2, end - start - 1, end - start, end - start + 1, end - start + 40] {
        let src = start + k % (end - start);
        assert!((out[k] - pcm.data[src] * g).abs() < 1e-4, "frame {k}: got {} want {}", out[k], pcm.data[src] * g);
    }
}

#[test]
fn fade_in_is_linear_and_fade_out_is_exponential_then_stops() {
    let mut m = mixer();
    m.apply(&frame(vec![purr(true, 0.35, 0.6)], vec![]));
    let v = &m.voices[0];
    assert!((v.gain - 0.0001).abs() < 1e-6, "starts at the WebAudio floor");
    render(&mut m, (0.175 * SR as f64) as usize);
    assert!((m.voices[0].gain - 0.4).abs() < 0.01, "half way through the ramp: {}", m.voices[0].gain);
    render(&mut m, (0.2 * SR as f64) as usize);
    assert!((m.voices[0].gain - 0.8).abs() < 1e-4, "ramp reached the gain");
    // off: time constant 0.6/3 = 0.2 s
    m.apply(&frame(vec![purr(false, 0.35, 0.6)], vec![]));
    render(&mut m, (0.2 * SR as f64) as usize);
    assert!((m.voices[0].gain - 0.8 * (-1.0f32).exp()).abs() < 0.005, "one time constant: {}", m.voices[0].gain);
    render(&mut m, (0.9 * SR as f64) as usize);
    assert_eq!(m.voices.len(), 1, "still fading before 2 * fade_out_s = 1.2 s");
    render(&mut m, (0.15 * SR as f64) as usize);
    assert!(m.voices.is_empty(), "stopped at 2 * fade_out_s");
}

#[test]
fn master_gain_enabled_hush_and_one_shots() {
    let mut m = mixer();
    let mut f = frame(vec![purr(true, 0.0, 0.2)], vec![OneShot { name: "fall".into(), rate: 1.0, gain: 1.0, stop_on_change: true }]);
    f.master_gain = 0.5;
    m.apply(&f);
    assert_eq!(m.voices.len(), 2);
    let loud = render(&mut m, 4000).iter().fold(0f32, |a, b| a.max(b.abs()));
    assert!(loud > 0.0 && loud <= 0.5 + 1e-3, "master gain caps the output: {loud}");
    // hush: loops fade over 0.05 s, the stop_on_change one-shot dies at once
    f.loops = vec![];
    f.one_shots = vec![];
    f.hush = true;
    m.apply(&f);
    render(&mut m, 8);
    assert!(m.voices.iter().all(|v| !matches!(v.kind, Kind::OneShot(..))));
    render(&mut m, (0.12 * SR as f64) as usize);
    assert!(m.voices.is_empty(), "loop gone after 2 * 0.05 s");
    // enabled=false hushes and starts nothing
    let mut off = frame(vec![purr(true, 0.1, 0.2)], vec![]);
    off.enabled = false;
    m.apply(&off);
    assert!(m.voices.is_empty());
}
