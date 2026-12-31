# Phase 1: Measure the engine on a real phone (serial)

Lane: serial
Depends-on: none
AI wall-clock: 2 h
pack: none (a measurement; nothing a user sees)
Owns: `plans/android-overlay-pet/contract.md`
Creates: `android/native/Cargo.toml`, `android/native/src/lib.rs`, `android/native/examples/phone_bench.rs`, `android/ci/bench-on-device.sh`, `plans/android-overlay-pet/progress/1-bench.md`, `plans/android-overlay-pet/progress/1-bench.json`
AX: AX-01 the bench script prints one JSON line per case and exits 1 when it cannot build, push or run, or a case is missing
Accept: `bash android/ci/bench-on-device.sh`

## Goal

Decide the renderer with numbers before any app code exists (the user asked for this as a phase-1 measurement).
On a desktop P-core (i5-14600KF, `rust/cat-engine/tests/accept-render.sh:6`) CPU `draw_item` costs p50 2.47-2.95 ms /
p95 2.98-3.44 ms per cat at px 1.6-2, and p95 10.5-10.7 ms at px 3.2 (`plans/native-linux-renderer/progress/1-render.md:21-24`).
Phones run at density 2.6-3.5 on slower cores, so the desktop numbers do not settle the phone case.

## Steps

0. Dev tools in user scope (deferred decision 10): `mise x rust@1.100.1 -- rustup target add aarch64-linux-android
   x86_64-linux-android`, `mise x rust@1.100.1 -- cargo install cargo-ndk --locked`; `ANDROID_NDK_HOME` = the newest
   installed NDK (r28+).
1. `android/native/` crate skeleton (A1 of `contract.md`): `Cargo.toml` with the path dependency on
   `rust/cat-engine`, an empty `src/lib.rs`, `[workspace]` of its own.
2. `examples/phone_bench.rs`: the method of `rust/cat-engine/benches/render_bench.rs` (same 8 poses and coats,
   same scratch pixmap of the damage box), with the golden manifest embedded by `include_bytes!` (the desktop bench
   reads it from a compile-time host path, `render_bench.rs:23`, so it cannot run on a phone), no budget exit, cases
   px = 1.0, 1.5, 2.0, 2.75, 3.5 for 1 and 4 cats, plus `World::step` time per frame with 1 and 4 cats.
3. `android/ci/bench-on-device.sh`: cargo through the `cargo_` wrapper convention (`accept-render.sh:12`),
   `cargo ndk -t arm64-v8a -t x86_64 build --release --example phone_bench`, ABI from
   `adb shell getprop ro.product.cpu.abi`, `adb push` to `/data/local/tmp`, run, print the JSON lines, write
   `progress/1-bench.json`. `ADB` env overrides the adb command (for `gphone adb <lease> <name> --`). Exits 1 on build,
   push or run failure, or when any px x cats case is missing from the output.
4. Run it on one GenPlay phone (order 1 phone, run, release the lease the same session) and on the local API 36
   emulator. The emulator number is pipeline proof only, never the decision basis.
5. Write `progress/1-bench.md` (phone model, Android version, SoC, numbers) and fill `renderScaleCap` and
   `maxExtraCats` in `contract.md` A8 by the D2 rule in the plan's decision register.

## Kill criterion

If the main cat at px 1.5 costs more than 10 ms p95 on the GenPlay phone, stop: the CPU path is out and the plan is
re-made around the GPU spike (`plans/native-linux-renderer/spike-gpu.md`, branch `spike/gpu-vello`: desktop vello 48.9% of one core for 8 cats at 4K vs WebKit 80.6%, scene build 0.82 ms/cat on the CPU).
