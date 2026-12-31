//! Cat Cursor Pet overlay for Linux/Wayland, drawn by the app itself: a wlr-layer-shell surface filled by the
//! `cat-engine` crate through `wl_shm`, with no web view. It takes the same argv, stdin commands and stdout lines as
//! `overlay-gtk4` (contract C1, plans/native-linux-renderer/contract.md).
//!
//! Phase 1 only: this is the stub the host lane (phase 4) replaces. It exits with a clear message instead of
//! pretending to draw, so nothing can select it by accident before phase 5 wires it in.

#[cfg(target_os = "linux")]
fn main() {
    eprintln!("CatCursorPetNative: not implemented yet (phase 4 of plans/native-linux-renderer)");
    std::process::exit(64);
}

#[cfg(not(target_os = "linux"))]
fn main() {}
