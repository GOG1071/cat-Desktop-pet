# Phase 4: Native Wayland host (lane host)

Lane: host
Depends-on: 1
Steps: lane-decides
AI wall-clock: 6 h
Owns: `rust/overlay-native/src/`
Creates: `rust/overlay-native/tests/protocol_test.rs`, `rust/overlay-native/tests/compose_test.rs`, `rust/overlay-native/tests/audio_test.rs`, `rust/overlay-native/tests/fixtures/`, `rust/overlay-native/tests/accept-host.sh`, `plans/native-linux-renderer/progress/3-host.md`
Accept: `bash rust/overlay-native/tests/accept-host.sh`
Tree node: `tree/3-host.md`

## Goal

A binary that does what `rust/overlay-gtk4` does with no GTK and no WebKit, speaking contract C1, composing `Frame`s
with `render::draw_item` (D9). Until the engine leaves merge it links the phase-1 stubs (test seam only).

- Layer surface (smithay-client-toolkit 0.21): `Layer::Overlay`, namespace `cat-cursor-pet`, all four anchors,
  exclusive zone -1, keyboard none (`overlay-gtk4/src/overlay.rs:93-102`); waits for the first `r` before mapping, 2 s
  timeout (C1). On configure and on output scale change, send `HostCmd::Resize{w,h,scale}` to `World`.
- Input region: empty at map; yarn circles as 2 px strips on `y` (`overlay-gtk4/src/overlay.rs:58-72`).
- Output choice on `r`: the output with that logical geometry (xdg-output), surface recreated there (`:82-90`).
- Pixel format (B6): prefer `Abgr8888` when the compositor lists it (same byte order as tiny-skia RGBA, plain copy);
  else `Argb8888` (always present) with an R/B swap in the blit. Never draw tiny-skia straight into shm bytes.
- Compose and damage (B5): merge this frame's dirty rects; per buffer keep the damage accumulated since that buffer was
  last attached; for each merged rect, draw every intersecting item into a reused scratch RGBA pixmap (cleared to
  transparent), then blit it into the shm buffer with the format conversion and `damage_buffer` it. Pool starts at 2
  buffers, grows to 3 when both are held by the compositor; if all 3 are held, skip the frame and carry the damage.
  Buffers are allocated lazily at first draw and on resize (N8; 3840x2160x4 = 33 MB each).
- Frame pacing and watchdog (N2): draw on `frame` callbacks capped by `maxFps`; a timer fallback commits if no callback
  arrives within max(3 frame intervals, 500 ms); the `watch_frames` remap (`overlay-gtk4/src/overlay.rs:186-225`)
  fires only after 3 consecutive fallback timeouts while visible, 30 s cooldown, so maxFps 10 does not trigger it.
- Audio (rodio 0.23 + symphonia, gapless on, N6): decode every MP3 to PCM once at start (before `ready`); custom source
  loops `loopStart..loopEnd` sample-exact; linear fade-in, exponential fade-out (tau = out/3, stop at 2*out), hush,
  master gain and `enabled` per `AudioFrame` (C2).
- stdin reader thread -> calloop channel; exit codes 10/11/12 per C1.

Tests: `protocol_test.rs` (every C1 command and envelope, `d:` flags; exit-code mapping from a fake globals list);
`compose_test.rs` (an orange test pixmap blitted into ARGB8888 bytes reads B,G,R,A; a 3-buffer rotation over 50 random
frames equals a full redraw byte for byte; skip-frame path); `audio_test.rs` (decoded sample count per sound equals the
LAME `Info` header count after delay/padding; loop start sample; envelope curves). `fixtures/` holds a click-probe
client and a `zwlr_virtual_pointer_v1` clicker (swaymsg cannot click in headless Sway). `accept-host.sh` runs the three
tests and a headless Sway smoke: maps after `r`, prints `ready`, a virtual click outside yarn reaches the probe below,
`y` with one circle takes the click, `WAYLAND_DISPLAY` pointing at a missing socket exits 11, `q` exits 0. Exit 10 is
covered only by the globals unit test (no compositor without layer-shell is installed: `which weston cage labwc` found
none). Progress notes to `progress/3-host.md`. Ends at "branch pushed" (D7).
