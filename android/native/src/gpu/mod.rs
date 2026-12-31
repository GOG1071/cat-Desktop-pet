//! GPU drawing for Android (cargo feature `gpu`, on by default): `cat_engine::render::gpu` records the item into a vello
//! scene, vello renders it into an Rgba8Unorm texture and a blit premultiplies it into a wgpu (Vulkan) surface made from
//! the window's `ANativeWindow`. ONE device serves every window. Without the feature, or when Vulkan or vello cannot start,
//! `present` returns `Err(reason)` and the engine falls back to the tiny-skia path (`Engine::gpu_failed`, never silent).

#[cfg(feature = "gpu")]
mod live;

use cat_engine::Item;
use std::any::Any;
use std::ffi::c_void;
use std::ptr::NonNull;

/// `renderer` in the config JSON (tuning.json): which draw path to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The default: the same as `Canvas` (Kotlin replays `Engine::record`; a `lockHardwareCanvas` failure switches to `Cpu`).
    Auto,
    /// The host replays a recorded display list on `Surface.lockHardwareCanvas()` (`Engine::record`); `render` is not used.
    Canvas,
    /// GPU only: a failure is an error, no fallback.
    Gpu,
    /// tiny-skia only.
    Cpu,
}

impl Mode {
    pub fn parse(s: &str) -> Result<Mode, String> {
        match s {
            "auto" => Ok(Mode::Auto),
            "canvas" => Ok(Mode::Canvas),
            "gpu" => Ok(Mode::Gpu),
            "cpu" => Ok(Mode::Cpu),
            other => Err(format!("config.renderer must be \"auto\", \"canvas\", \"gpu\" or \"cpu\", got {other:?}")),
        }
    }
}

/// The window a frame goes to.
pub struct Target {
    /// The `ANativeWindow*`; it is also the window's identity (a new Surface is a new pointer).
    pub window: NonNull<c_void>,
    /// The buffer size in px (`ANativeWindow_getWidth/Height`, what Kotlin fixed the SurfaceView to).
    pub size: (u32, u32),
    /// Keeps the native window alive as long as the wgpu surface made from it.
    pub hold: Box<dyn Any>,
}

/// The shared device and the per-window surfaces; nothing exists until the first `present`.
#[derive(Default)]
pub struct Gpu {
    #[cfg(feature = "gpu")]
    live: Option<live::Live>,
}

#[cfg(feature = "gpu")]
impl Gpu {
    /// Draws `item` into window `id` (see `surface::present` for the origin/`k` meaning). `Ok(false)` = the compositor took
    /// no frame now (occluded, outdated): nothing was shown, try again next frame.
    pub fn present(&mut self, id: i32, target: Target, item: &Item, left_px: i32, top_px: i32, density: f64, k: f64) -> Result<bool, String> {
        let origin = (left_px as f64 / density, top_px as f64 / density);
        if self.live.is_none() {
            self.live = Some(live::Live::new(&target)?);
            if let Some(l) = &self.live {
                crate::logcat::info(&format!("gpu renderer on: {}", l.adapter));
            }
        }
        self.live.as_mut().ok_or("gpu not started")?.draw(id, target, item, origin, k)
    }

    /// Drops the windows whose id is not in `ids` (the Surface behind them is gone or replaced).
    pub fn retain(&mut self, ids: &[i32]) {
        if let Some(l) = &mut self.live {
            l.retain(ids);
        }
    }

    /// Drops every surface and the device, which disconnects the windows from Vulkan so the CPU path can lock them.
    pub fn release(&mut self) {
        self.live = None;
    }

    pub fn adapter(&self) -> Option<&str> {
        self.live.as_ref().map(|l| l.adapter.as_str())
    }
}

#[cfg(not(feature = "gpu"))]
impl Gpu {
    pub fn present(&mut self, _: i32, _: Target, _: &Item, _: i32, _: i32, _: f64, _: f64) -> Result<bool, String> {
        Err("built without the gpu feature".into())
    }
    pub fn retain(&mut self, _: &[i32]) {}
    pub fn release(&mut self) {}
    pub fn adapter(&self) -> Option<&str> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_modes_parse_and_anything_else_is_an_error() {
        assert_eq!(Mode::parse("auto"), Ok(Mode::Auto));
        assert_eq!(Mode::parse("canvas"), Ok(Mode::Canvas));
        assert_eq!(Mode::parse("gpu"), Ok(Mode::Gpu));
        assert_eq!(Mode::parse("cpu"), Ok(Mode::Cpu));
        assert!(Mode::parse("vulkan").is_err());
    }
}
