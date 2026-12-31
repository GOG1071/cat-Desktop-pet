# Progress: 3-host (phase 4, native Wayland host)

Branch `feat/native-phase4` (from fork/main 9621e1e). Accept: `bash rust/overlay-native/tests/accept-host.sh` green 5 of 5 runs.

## Milestones

1. Cargo.toml dep (deviation, below). 2. Host + protocol + compose + audio modules. 3. Tests (protocol, compose, audio).
4. Fixtures (`tests/fixtures/`: `main.rs` virtual-pointer clicker, `click-probe.sh`, `smoke.sh`) and `accept-host.sh`.

## Deviations from the frozen file list / contract text (all reported to the coordinator)

- `rust/overlay-native/Cargo.toml` gained `tiny-skia = "0.12"` (approved by the coordinator): the host cannot name
  `tiny_skia::PixmapMut`, which `render::draw_item` takes, without it. `rust/Cargo.lock` gained the one matching line.
- New test-only env `CATPET_TEST_STUB_ENGINE=1` (read once, logged, never set by the main app). The phase-1 `World` and
  `draw_item` stubs panic, so the smoke needs a host-side engine seam: `engine::Engine` trait, `CatEngine` (real) and
  `StubEngine` (one orange 100x100 square at the surface centre). It is NOT in contract C1's test-only list; the Owner
  may add it there or delete the stub once phases 2-3 land.
- The crate gained `src/lib.rs` (+ `engine.rs`, `protocol.rs`, `compose.rs`, `audio/`, `host/`) so tests link the logic
  without a compositor; `main.rs` only calls `overlay_native::host::run()`.
- Fixture clients are built as a test target (`tests/fixtures/main.rs`, run with `--exact virtual_click` and
  `CATPET_CLICK=x,y,w,h`), because adding a `[[bin]]` or `[[example]]` needs Cargo.toml and `src/bin/` would ship in release builds.

## Plan facts that proved wrong or missing (evidence)

- `Item::Cat(Pose, DrawOpts)` carries no screen position (contract.rs:157). JS draws at `translate(c.x, c.y)`
  (`www/pet-app.js:1190`) and `pose.root.y` is the floor in cat units (`rig.js:360`), so the host cannot cull items per
  damage rect: it draws every item into every merged damage rect and lets `draw_item` clip. Correct, but wasteful at 8
  cats with several rects; phase 5/6 should settle where the position lives (Owner decision) before measuring CPU.
- `swaymsg seat seat0 cursor press` does nothing in headless Sway (`get_inputs` is empty; no pointer device): confirmed.
  `zwlr_virtual_pointer_v1` works, but `motion_absolute` extents are the bounding box of the WHOLE output layout, not one
  output (a click at 300,300 with extents 1920x1080 landed at x=500 on a 3200-wide layout). Sway also does not re-pick the
  surface under a pointer that stands still when an input region changes, so the clicker arrives from a few px away.
- Headless Sway offers `Abgr8888` (log line `overlay: shm format Abgr8888`), so the smoke exercises the plain-copy path; the
  `Argb8888` swap path is covered by `compose_test` only. A deliberate break of each (no swap in Argb: compose_test red;
  swap in Abgr: compose_test and smoke red, centre pixel `0 128 255`) was restored.
- The 2 s no-`r` fallback maps on the compositor's choice of output, not "the output under the cursor" (C1): Wayland gives
  a client no cursor position, and with no output argument wlroots picks the focused output. Logged as such.

## Known gaps

- Watchdog/fallback timers and the remap are written to the plan but have no automated test (headless Sway always sends
  frame callbacks, and a stalled compositor cannot be built there). Frame pacing ran only at the stub's 30 fps default.
- Audio: mixer, envelopes, loop seam and decode counts are tested without a device; no sound was heard (headless, no
  output device). `Audio::apply` logs once when no device opens and the host goes on without sound.
- Integer scale only (as planned). With the real engine absent, `World::apply/step` panic (phase-1 stubs), so the binary
  without `CATPET_TEST_STUB_ENGINE=1` aborts until phases 2-3 are merged.
