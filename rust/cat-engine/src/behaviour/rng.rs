//! mulberry32, the generator the phase-1 JS reference installs as `Math.random` (tools/golden/trace-behaviour.mjs).

#[derive(Debug, Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed as u32)
    }
    /// The next value in [0, 1).
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
    /// The generator state; `Rng::new(state as u64)` restores it.
    pub fn state(&self) -> u32 {
        self.0
    }
    /// `pet-social.js rnd(a, b)`.
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + self.next() * (b - a)
    }
}
