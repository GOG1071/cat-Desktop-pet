//! Sound (contract A7): the desktop decoder and mixer, compiled from `rust/overlay-native` with `#[path]` (no copy, no
//! edit of overlay-native). `mix.rs` does `use super::decode`, so both are siblings inside this one module. The original
//! MP3s come in through `decode.rs`'s `include_bytes!`, which resolves from that file.
//!
//! Threads: the render thread forwards each `StepOut.audio` ([`forward`]); Kotlin's audio thread pulls 10 ms chunks
//! ([`Audio::render`]). The mixer behind its mutex is the only object the two threads share.

#[path = "../../../rust/overlay-native/src/audio/decode.rs"]
pub mod decode;
#[path = "../../../rust/overlay-native/src/audio/mix.rs"]
pub mod mix;

use cat_engine::AudioFrame;
use std::sync::{Arc, Mutex};

type Shared = Arc<Mutex<mix::Mixer>>;

/// The mixer the render thread forwards to: the latest one `Audio::create` made.
static ACTIVE: Mutex<Option<Shared>> = Mutex::new(None);

/// One Kotlin audio track's side of the mixer.
pub struct Audio {
    mixer: Shared,
}

impl Audio {
    /// Decodes every sound (the cost is here, once) and makes this mixer the one `forward` feeds.
    pub fn create(sample_rate: i32) -> Result<Audio, String> {
        let rate = u32::try_from(sample_rate).ok().filter(|r| *r > 0).ok_or_else(|| format!("bad sample rate {sample_rate}"))?;
        let sounds = decode::Sounds::load()?;
        let mixer = Arc::new(Mutex::new(mix::Mixer::new(sounds, rate)));
        *ACTIVE.lock().map_err(|_| "audio registry poisoned")? = Some(mixer.clone());
        Ok(Audio { mixer })
    }

    /// Fills `out` (interleaved stereo f32) with the next chunk.
    pub fn render(&self, out: &mut [f32]) -> Result<(), String> {
        if out.len() % 2 != 0 {
            return Err(format!("audio chunk of {} floats is not stereo", out.len()));
        }
        self.mixer.lock().map_err(|_| "mixer poisoned")?.render(out);
        Ok(())
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        if let Ok(mut a) = ACTIVE.lock() {
            if a.as_ref().is_some_and(|m| Arc::ptr_eq(m, &self.mixer)) {
                *a = None;
            }
        }
    }
}

/// The render thread's side: hands one frame's audio wishes to the live mixer. No mixer (sound never opened) is not an
/// error: the Sound row already says so (PACK step 13).
pub fn forward(frame: &AudioFrame) -> Result<(), String> {
    let mixer = ACTIVE.lock().map_err(|_| "audio registry poisoned")?.clone();
    if let Some(m) = mixer {
        m.lock().map_err(|_| "mixer poisoned")?.apply(frame);
    }
    Ok(())
}
