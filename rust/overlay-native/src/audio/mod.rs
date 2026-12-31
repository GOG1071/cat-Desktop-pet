//! Audio out: the original MP3s decoded once (before `ready`), mixed by `mix::Mixer`, played through rodio's default
//! device. No device (a headless session) is logged by the caller and the host runs without sound.

pub mod decode;
pub mod mix;

use cat_engine::AudioFrame;
use rodio::Source;
use std::sync::{Arc, Mutex};

const CHUNK_FRAMES: usize = 512;

/// The rodio source: pulls stereo frames from the shared mixer in chunks, so the lock is taken once per chunk.
struct MixSource {
    mixer: Arc<Mutex<mix::Mixer>>,
    rate: u32,
    buf: Vec<f32>,
    at: usize,
}

impl Iterator for MixSource {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.at >= self.buf.len() {
            if let Ok(mut m) = self.mixer.lock() {
                m.render(&mut self.buf);
            }
            self.at = 0;
        }
        self.at += 1;
        Some(self.buf[self.at - 1])
    }
}

impl Source for MixSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        rodio::ChannelCount::new(2).expect("2 channels")
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        rodio::SampleRate::new(self.rate).expect("non-zero rate")
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

struct Live {
    mixer: Arc<Mutex<mix::Mixer>>,
    // keeps the output stream open
    _sink: rodio::stream::MixerDeviceSink,
}

/// Sounds decoded at start; the output device is opened on the first frame with sound enabled, so a user with sound off
/// pays for no audio stream.
pub struct Audio {
    sounds: Option<decode::Sounds>,
    live: Option<Live>,
}

impl Audio {
    /// Decodes every sound (before `ready`). `Err` text is for one `log` line.
    pub fn load() -> Result<Audio, String> {
        Ok(Audio { sounds: Some(decode::Sounds::load()?), live: None })
    }

    fn open(&mut self) -> Result<(), String> {
        let sounds = self.sounds.take().ok_or("audio output already failed")?;
        let mut sink = rodio::DeviceSinkBuilder::open_default_sink().map_err(|e| format!("no audio output: {e}"))?;
        sink.log_on_drop(false);
        let rate = sink.config().sample_rate().get();
        let mixer = Arc::new(Mutex::new(mix::Mixer::new(sounds, rate)));
        sink.mixer().add(MixSource { mixer: mixer.clone(), rate, buf: vec![0.0; CHUNK_FRAMES * 2], at: CHUNK_FRAMES * 2 });
        self.live = Some(Live { mixer, _sink: sink });
        Ok(())
    }

    /// Applies one frame. `Err` is returned once, when the output device cannot be opened (the host logs it and goes on
    /// without sound).
    pub fn apply(&mut self, frame: &AudioFrame) -> Result<(), String> {
        let mut err = Ok(());
        if frame.enabled && self.live.is_none() && self.sounds.is_some() {
            err = self.open();
        }
        if let Some(l) = &self.live {
            if let Ok(mut m) = l.mixer.lock() {
                m.apply(frame);
            }
        }
        err
    }
}
