//! Decodes the original MP3s (`rust/cat-engine/assets/sounds`, contract C3) to PCM once, gapless: the LAME delay and
//! padding are trimmed, so a loop point is sample-exact. rodio decodes with symphonia.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

/// Interleaved f32 PCM of one sound.
#[derive(Debug, Clone)]
pub struct Pcm {
    pub channels: u16,
    pub rate: u32,
    pub data: Vec<f32>,
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.data.len() / self.channels.max(1) as usize
    }
}

macro_rules! sounds {
    ($($n:literal),*) => {
        /// (name, MP3 bytes) of every sound `sounds.js` ships.
        pub const MP3S: &[(&str, &[u8])] = &[$(($n, include_bytes!(concat!("../../../cat-engine/assets/sounds/", $n, ".mp3")))),*];
    };
}
sounds!("meow1", "meow2", "meow3", "meow4", "mew1", "mew2", "pat", "pats", "rub", "drop", "fall", "purr", "roll", "sleep");

const LOOPS_JSON: &str = include_str!("../../../cat-engine/assets/sounds/loops.json");

pub fn decode_mp3(bytes: &'static [u8]) -> Result<Pcm, String> {
    use rodio::Source;
    let dec = rodio::Decoder::builder()
        .with_data(Cursor::new(bytes))
        .with_gapless(true)
        .with_hint("mp3")
        .build()
        .map_err(|e| e.to_string())?;
    let (channels, rate) = (dec.channels().get(), dec.sample_rate().get());
    Ok(Pcm { channels, rate, data: dec.collect() })
}

/// Every sound decoded, plus the loop points `[start, length]` in seconds.
pub struct Sounds {
    pub pcm: HashMap<String, Arc<Pcm>>,
    pub loops: HashMap<String, (f64, f64)>,
}

impl Sounds {
    pub fn load() -> Result<Sounds, String> {
        let mut pcm = HashMap::new();
        for (name, bytes) in MP3S {
            pcm.insert(name.to_string(), Arc::new(decode_mp3(bytes).map_err(|e| format!("{name}.mp3: {e}"))?));
        }
        let v: serde_json::Value = serde_json::from_str(LOOPS_JSON).map_err(|e| format!("loops.json: {e}"))?;
        let mut loops = HashMap::new();
        for (k, a) in v["loops"].as_object().ok_or("loops.json: no loops")? {
            let (s, l) = (a[0].as_f64().ok_or("loop start")?, a[1].as_f64().ok_or("loop length")?);
            loops.insert(k.clone(), (s, l));
        }
        Ok(Sounds { pcm, loops })
    }
}
