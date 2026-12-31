# Phase 1: Contract, stubs, references, harnesses, baseline (serial)

Lane: serial
Depends-on: none
AI wall-clock: 6 h
Owns: `plans/native-linux-renderer/contract.md`, `rust/Cargo.toml`, `rust/Cargo.lock`
Creates: `rust/cat-engine/Cargo.toml`, `rust/cat-engine/src/lib.rs`, `rust/cat-engine/src/contract.rs`, `rust/cat-engine/src/render/mod.rs`, `rust/cat-engine/src/behaviour/mod.rs`, `rust/cat-engine/src/world.rs`, `rust/cat-engine/tests/contract_test.rs`, `rust/cat-engine/tests/dep_smoke.rs`, `rust/cat-engine/tests/golden/`, `rust/cat-engine/tests/traces/`, `rust/cat-engine/assets/`, `rust/overlay-native/Cargo.toml`, `rust/overlay-native/src/main.rs`, `rust/overlay-native/tests/dep_smoke.rs`, `tools/golden/package.json`, `tools/golden/dump-assets.mjs`, `tools/golden/render-goldens.mjs`, `tools/golden/trace-behaviour.mjs`, `tools/golden/extents.mjs`, `tools/golden/accept-phase1.sh`, `tools/sway-headless/run.sh`, `tools/sway-headless/cpu.sh`, `tools/sway-headless/capture-toast.sh`, `plans/native-linux-renderer/baseline.md`
AX: n/a because these are test harness scripts, not agent tools
Accept: `bash tools/golden/accept-phase1.sh`
Tree node: `tree/0-root.md` (root does this before spawning leaves)

## Goal

Everything the three lanes need, committed and frozen before any lane spawns.

1. Workspace (`rust/Cargo.toml`): add `cat-engine` and `overlay-native` to `members`; add only `overlay-native` to
   `default-members` (today `[".", "overlay-gtk4"]`, :13-15) so `cargo build --release --locked` in packaging
   (`packaging/linux/build-deb.sh:29`, `PKGBUILD:21`) builds it; `cat-engine` builds as its dependency. `overlay-native`
   is gated like `overlay-gtk4`: empty `main` on non-Linux and all deps under `[target.'cfg(target_os = "linux")'.dependencies]`,
   so the Windows/macOS jobs compile an empty binary and nothing else (B4/N3).
2. Profile (B4): keep `[profile.release]` (`opt-level = "z"`, `rust/Cargo.toml:51-56`) for the existing app; add
   `[profile.release.package.cat-engine]`, `.overlay-native`, `.tiny-skia`, `.tiny-skia-path` with `opt-level = 3`.
   The binary crate itself is overridden, so fat LTO for `CatCursorPetNative` runs at 3. `panic = "abort"` stays: a
   panic anywhere (audio thread included) is a crash exit, which the D6 fallback handles.
3. Stubs: `contract.rs` types and the `render`, `behaviour`, `world` signatures of contract C2; `dep_smoke.rs` in both
   crates calls one API of every planned crate (C4.7), including one tiny-skia two-point conical gradient with start
   radius 4 (`rig.js:993`; tiny-skia 0.12 `RadialGradient::new(start, r0, end, r1, ..)`, `src/shaders/radial_gradient.rs:120`).
4. JS reference harness (`tools/golden/`, Bun + `@napi-rs/canvas`): load `www/engine/{pose,rig,clips,controller}.js`,
   `www/pet-social.js`, `www/pet-app.js` with a DOM stub (`#pet`, `#hud-toast`) and an AudioContext recorder that is
   always "decoded"; `Math.random` = seeded mulberry32; clock driven by the script. Outputs: dumps (C3), render goldens
   (C4.1), clip samples (C4.3), traces with audio frames (C4.4), extents -> `CAT_BOX` (C4.5), JS per-cat draw time, and whole-frame goldens at seed 1, t = 5 s for 1 and 8 cats (scripted inputs as recorded) for the phase-6 frozen-clock check.
5. Toast golden (C4.2): `capture-toast.sh` runs the existing GTK4 WebKit helper in headless Sway, sends the `toast`
   action, captures with `grim` at 1.0 s (fully shown); records `fc-match system-ui` and `fc-match sans-serif`.
6. Headless Sway harness (`run.sh`): private `XDG_RUNTIME_DIR` and `XDG_DATA_HOME` (`mktemp -d`),
   `WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1`, outputs created at given modes (3840x2160 for the README case),
   solid background, `grim` captures. Never touches the user's session.
7. Baseline (`cpu.sh`, B3), per process (main `CatCursorPet`, helper, each `WebKitWebProcess`, `WebKitNetworkProcess`,
   any GPU process), `/proc/<pid>/stat` utime+stime over 60 s, n=3 runs: (a) README scenario headless: 8 cats, size
   160%, 3840x2160 output, 60 fps, roam, sound off; (b) maxFps 30 and 60 with 1 and 4 cats; (c) read-only sample of the
   user's already running app if one runs (no restart, no config change), with its settings and `hyprctl monitors`
   scale recorded. All to `baseline.md`.

`accept-phase1.sh` runs `cargo test -p cat-engine --test contract_test --test dep_smoke`,
`cargo test -p overlay-native --test dep_smoke`, `dump-assets.mjs --check`, and checks goldens, traces, extents,
toast golden, `run.sh`, `cpu.sh` and `baseline.md` (with all three sections) exist. Before committing, hand-edit one
coat in the dump and confirm the Accept goes red, then restore. Freeze the contract after this passes.
