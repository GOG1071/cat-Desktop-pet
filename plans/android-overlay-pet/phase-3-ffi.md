# Phase 3: Rust JNI crate (lane ffi)

Lane: ffi
Depends-on: 2
Steps: lane-decides
AI wall-clock: 4 h
pack: docs/review/android-overlay-pet
Owns: `android/native/src/lib.rs`, `android/native/Cargo.toml`, `android/ci/test-native.sh`
Creates: `android/native/src/jni_api.rs`, `android/native/src/touch.rs`, `android/native/src/windows.rs`, `android/native/src/surface.rs`, `android/native/src/audio.rs`
Accept: `bash android/ci/test-native.sh`

## Goal

Implement A2, A3, A4 (window records, Surface drawing) and A7 (decoder and mixer via `#[path]`) of `contract.md`, so
`android/native/tests/contract_test.rs` goes green on the host, the `.so` exports exactly `jni-exports.txt`, and the
crate builds for `aarch64-linux-android`. Never edits `rust/**`, `contract.md` or `jni-exports.txt`; a decision the
register does not hold: stop and report it.

## Notes

- Touch mapping and the follow-mode override live in `touch.rs` as plain functions (host-testable); JNI glue in
  `jni_api.rs`; `catch_unwind` on every export (A2).
- Window records: the cat's box from `StepOut.frame.dirty` (`world.rs:260` builds `CAT_BOX` x scale), the yarn's box2,
  no margin (Kotlin adds it, A4).
- Surface drawing uses the `ndk` crate's `NativeWindow`: `set_buffers_geometry(.., RGBA_8888)`, lock, draw into a
  tiny-skia `PixmapMut` over the locked buffer (respect the buffer stride), post.
- Dependencies exactly as A1 (`rodio` with `symphonia-mp3` only).
- `test-native.sh` may be tightened by this lane (it owns it now), never loosened.
- Ends at "branch pushed, report to the lead"; phase 5 opens PR 1 (D5).
