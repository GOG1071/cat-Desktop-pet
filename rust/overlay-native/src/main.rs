//! Cat Cursor Pet overlay for Linux/Wayland, drawn by the app itself: a wlr-layer-shell surface filled by the
//! `cat-engine` crate through `wl_shm`, with no web view. It takes the same argv, stdin commands and stdout lines as
//! `overlay-gtk4` (contract C1, plans/native-linux-renderer/contract.md). The logic lives in the library half.

#[cfg(target_os = "linux")]
fn main() {
    std::process::exit(overlay_native::host::run());
}

#[cfg(not(target_os = "linux"))]
fn main() {}
