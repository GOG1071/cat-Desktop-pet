# Contract: Android overlay pet (rev 1.1)

Owner: plan author (t1k-planner for this plan). Lanes (phases 3 and 4) never edit this file; a change request goes to
the Owner, who re-briefs. Rev 1 was committed by phase 2 with phase 1's numbers in A8 and the Owner's decisions on
phase 1 (A8). Checked by `android/native/tests/contract_test.rs` (A3, Rust side), `android/native/jni-exports.txt` (A2, both
sides) and `android/ci/verify-release-build.sh` (A9).

User-visible words are NOT in this file: `docs/review/android-overlay-pet/PACK.md` § "What the user sees and does" is
the one source for every string, state and button label.

Engine facts this contract builds on (cited, not restated):
- `World::new(seed)` `rust/cat-engine/src/world.rs:66`, `World::apply(&HostCmd, now_ms)` `world.rs:104`,
  `World::step(dt, now_ms) -> StepOut` `world.rs:143`, `World::probe() -> Vec<Probe>` `world.rs:273`
  (`Probe {x, y, state, hotspot, yarn}` `world.rs:32-38`).
- `HostCmd` `rust/cat-engine/src/contract.rs:179-190`: `Fast(String)` carries the desktop fast strings unchanged.
- Desktop stdin grammar: `plans/native-linux-renderer/contract.md:16-28` (C1). Settings keys: same file `:30-35`.
- `draw_item(pm, item, origin, dpr)` `rust/cat-engine/src/render/mod.rs:41`; tiny-skia premultiplied RGBA8
  (`rust/overlay-native/src/compose.rs:5`).
- `StepOut.audio: AudioFrame` `contract.rs:217-237`; desktop mixer `rust/overlay-native/src/audio/mix.rs:42-138`.

## A1. Crate, ABIs, SDK levels

- Rust crate `cat-engine-android` at `android/native/` (its own Cargo workspace and `Cargo.lock`; path dependency
  `../../rust/cat-engine`). It is NOT a member of `rust/Cargo.toml`, so desktop builds and the native-linux-renderer
  lanes are untouched. `crate-type = ["cdylib", "rlib"]` (rlib so host tests link it). Library: `libcat_engine_android.so`.
  Other dependencies: `jni`, `ndk` (NativeWindow), `serde_json`, `tiny-skia 0.12` (same as the engine), and `rodio 0.23`
  with `default-features = false, features = ["symphonia-mp3"]` ONLY (decoder for A7; never `playback`, which pulls
  cpal/oboe and a second audio output).
- Toolchain: rust 1.100.1 through mise, as `rust/cat-engine/tests/accept-render.sh:12` does; targets
  `aarch64-linux-android`, `x86_64-linux-android`; `cargo-ndk` 4.x.
- ABIs: `arm64-v8a` and `x86_64` (the local API 36 AVD is x86_64: `~/.android/avd/Pixel_API36_arm.avd/config.ini`
  `abi.type=x86_64`; also ChromeOS).
- NDK: one pinned version in `android/gradle.properties` key `catpet.ndkVersion` (r28 or newer: 16 KB aligned by
  default, DOCUMENTED developer.android.com/guide/practices/page-sizes, retrieved 2026-12-31; NDK 28.1.13356709 and
  29.0.14206865 are installed locally). CI reads the same key. Alignment is still checked, never assumed (A9).
- `minSdk 26` (first level with `TYPE_APPLICATION_OVERLAY`), `targetSdk 36` and `compileSdk 36` (Play requires API 36
  for new apps and updates since 2026-08-31, DOCUMENTED support.google.com/googleplay/android-developer/answer/11926878,
  retrieved 2026-12-31).
- applicationId `com.catcursorpet.app` (no studio or person name; `check-package-id.cjs` 2026-12-31:
  `no-public-listing`; Play Console is the final authority when the app is created).
- Fonts: fontdb has no Android branch (`fontdb-0.23.0/src/lib.rs:461`), so the engine loads no font on Android; the
  toast is off (A4), so nothing needs one. `toast.rs:87-90` `fc-match` fails gracefully (`.ok()`).

## A2. JNI surface

Kotlin object `com.catcursorpet.app.engine.NativeEngine`; Rust exports `Java_com_catcursorpet_app_engine_NativeEngine_*`.
The exact export names are listed one per line in `android/native/jni-exports.txt`; `test-native.sh` checks the built
`.so` exports exactly that list (`nm -D --defined-only`), and the JVM test `JniSurfaceTest` checks `NativeEngine`'s
`external fun` names against the same file. All `h` calls happen on ONE thread (the service's render `HandlerThread`).

| Kotlin | Meaning |
|---|---|
| `nativeCreate(seed: Long, configJson: String, wPx: Int, hPx: Int, density: Float): Long` | `World::new`, then `Resize`, `Fast("b:0,0,w,h")`, `Config{silent:true}` |
| `nativeConfig(h: Long, configJson: String)` | `HostCmd::Config{silent:true, config}` (A6 keys only) |
| `nativeResize(h: Long, wPx: Int, hPx: Int, density: Float)` | `Resize{w: wPx/density, h: hPx/density, scale: density}` then `Fast("b:0,0,wPx,hPx")` |
| `nativeTouch(h: Long, kind: Int, xPx: Float, yPx: Float, target: Int, nowMs: Double)` | A3 table |
| `nativeAction(h: Long, actionJson: String)` | `HostCmd::Action` (meow, purr, tossYarn, ...) |
| `nativeVisible(h: Long, on: Boolean)` | `HostCmd::Visible` |
| `nativeStep(h: Long, dtMs: Double, nowMs: Double, out: FloatArray): Int` | `World::step`; writes one record per window `[id, x0, y0, x1, y1]` (the item's own box in physical px, NO margin), returns the record count |
| `nativeRender(h: Long, id: Int, surface: Surface, leftPx: Int, topPx: Int): Boolean` | draws the items of window `id` into the Surface (A4), `false` = nothing changed. "Unchanged" means the same item, the same `leftPx/topPx` and the same Surface; the engine keeps its reference to the window, so a re-added window (Show, play mode) is a new Surface and draws again. Buffer px per CSS px is `min(density, renderScaleCap)` and equals the Surface size / window size x density, because Kotlin sizes each buffer `window x min(1, renderScaleCap / density)` |
| `nativeProbe(h: Long): String` | debug builds: `World::probe()` as JSON, for the A5 log lines |
| `nativeAudioCreate(sampleRate: Int): Long` / `nativeAudioRender(a: Long, out: FloatArray)` / `nativeAudioDestroy(a: Long)` | A7 |
| `nativeDestroy(h: Long)` | drops the World |

Window ids: cat `i` (0 = main cat, then `extraCats` order) is `2*i`; its yarn is `2*i + 1`. If `Frame.items` does not
say which pet an item belongs to, the crate matches items to pets by `World::probe()` positions.
Errors: every export wraps its body in `catch_unwind`; a panic or `Err` throws `IllegalStateException(<reason>)` into
Kotlin, which logs it, removes the windows and shows the PACK step 14 notification. No silent fallback.

## A3. Touch mapping (MotionEvent `rawX/rawY`, physical screen px)

`kind`: DOWN=0, MOVE=1, UP=2, CANCEL=3, LONG=4. `target`: CAT=1, YARN=2, PLAY=3. Kotlin classifies gestures with the
platform thresholds (`ViewConfiguration.getScaledTouchSlop()`, `getDoubleTapTimeout()`) and `longPressMs` (A8).

| Gesture | Sent to the engine |
|---|---|
| DOWN on YARN | `Fast("d:0,x,y,2")` (flag bit 2 = direct yarn hit, desktop C1 `:19`) |
| MOVE (any target, finger down) | `Fast("m:x,y")` |
| UP / CANCEL after a YARN or CAT DOWN | `Fast("u:0,x,y")` |
| DOWN on CAT | `Fast("d:0,x,y,0")` (a click next to the cat: `reactClicks`) |
| LONG on YARN (no move beyond touch slop) | `Fast("u:0,x,y")`, then `Fast("d:1,x,y,2")`, `Fast("u:1,x,y")` (the desktop right-click toss) |
| LONG on CAT | `Action{action:"purr", payload:null}` |
| Second tap on a CAT within the double-tap timeout | nothing to the engine; Kotlin starts play mode (A4) |
| DOWN/MOVE/UP on PLAY | as the CAT rows, flag 0 |

Finger following: on the first DOWN, when the user's `mode` is not `follow`, the crate sends
`Config{silent:true}` with `mode:"follow"`; `followReleaseMs` (A8) after the last UP it sends the user's mode back.
A touch that starts on another app is delivered to that app only (an outside watcher gets zeroed coordinates), so
outside play mode cats follow the finger only during a gesture that started on a cat or a yarn ball. Kotlin passes
`rawX/rawY`, never view-relative coordinates, because a window may move during the gesture.

## A4. Window model

- One `TYPE_APPLICATION_OVERLAY` window per cat and one per yarn ball: `FLAG_NOT_FOCUSABLE | FLAG_LAYOUT_NO_LIMITS`,
  `LayoutParams.format = PixelFormat.TRANSLUCENT`, touchable, holding one `SurfaceView` with `setZOrderOnTop(true)` and
  `holder.setFormat(PixelFormat.RGBA_8888)`; Rust calls `ANativeWindow_setBuffersGeometry(..., RGBA_8888)` before the
  first `lock` (a default RGB_565/RGBX holder would drop alpha).
- Size: Kotlin (`OverlayWindows`) adds `windowMarginDp` (A8) to each side of the `nativeStep` record; the window is
  moved with `WindowManager.updateViewLayout` only when the record leaves the window's inner box (hysteresis), so most
  frames redraw without moving the window. The whole window rectangle, transparent corners included, takes touches
  (PACK says so).
- No full-screen visible window outside play mode: Android 12+ blocks touches that pass through a visible
  `FLAG_NOT_TOUCHABLE` overlay above 0.8 opacity (DOCUMENTED developer.android.com/about/versions/12/behavior-changes-all,
  retrieved 2026-12-31), and the cats would have to be drawn at 80% opacity to avoid it.
- Play mode: one extra full-screen, fully transparent, touchable window under the cat windows, plus the "Stop playing"
  chip; it takes every touch (the app below gets none) and is removed after `playIdleMs` (A8) with no touch or on the
  chip. Started by the notification action or a double tap on a cat (A3).
- Rendering (default, phase 1 may change it): tiny-skia CPU into the window Surface through `ANativeWindow_lock` /
  `unlockAndPost`, buffer size = window size x `min(density, renderScaleCap)`; the compositor scales the buffer up.
- Click ripples and the toast are off on Android (`clickRipples:false`, every config `silent:true`).

## A5. Frame loop, lifecycle, debug hooks

- `Choreographer` on the render `HandlerThread`, throttled to `maxFps` (15, 30 or 60; default 60); battery saver on ->
  15. The delivered rate is always an exact divisor of the display refresh rate (`Display.getRefreshRate`; 60 Hz: 60, 30,
  20 fps), so frames land on a steady vsync multiple. `FrameGovernor` measures each frame's cost (EWMA) and steps the rate
  down one divisor (not below 20 fps) when it exceeds `frameBudgetMs` scaled to the current frame interval
  (`frameBudgetMs` is defined at 30 fps), and back up after 90 frames under 70% of the faster step's budget; `maxFps` is
  the upper cap. The render thread runs at `THREAD_PRIORITY_DISPLAY`. Debug builds log `catpet: fps=<n> ...` on every
  change. Frames with no change (`nativeRender` returns false for every window) post nothing.
- Screen off (`ACTION_SCREEN_OFF`): loop stopped, `nativeVisible(false)`; screen on / user present: `nativeVisible(true)`,
  loop resumed. Rotation or display size change: `nativeResize`, windows re-placed.
- Hide: windows removed, loop stopped, the World kept (positions kept); Show: windows re-added, loop resumed.
  Stop: World destroyed, service stopped, notification removed.
- Foreground service type `specialUse`, `PROPERTY_SPECIAL_USE_FGS_SUBTYPE` = "Shows animated pet cats over other apps
  while the user has them switched on"; permissions `SYSTEM_ALERT_WINDOW`, `FOREGROUND_SERVICE`,
  `FOREGROUND_SERVICE_SPECIAL_USE`, `POST_NOTIFICATIONS`. Started only from the visible settings Activity (the app then has a
  visible window, which is what the Android 15 background-start rule asks for, DOCUMENTED
  developer.android.com/about/versions/15/behavior-changes-15, retrieved 2026-12-31), and `startForeground()` runs in
  `onStartCommand`, BEFORE the first overlay window: `startForegroundService()` obliges the service to call it within
  seconds, and the engine and windows start on the render thread afterwards (rev 1.1, phase 5; was "after the first
  overlay window is shown"). `START_NOT_STICKY` (if Android kills the process the cats are gone until the user starts them
  again, PACK step 14); no start on boot.
- Notification channel `pet` (low importance), actions Play, Hide/Show, Stop (words: PACK step 5).
- Debug builds only (`BuildConfig.DEBUG`): the launch extra `autostart=1` starts the cats without the button; log tag
  `catpet` with these lines, which `device-smoke.sh` reads:
  `catpet: frame n=<count>` every 30 frames; `catpet: touch kind=<kind> target=<target>` per gesture;
  `catpet: probe <nativeProbe JSON>` once per second; `catpet: resize w=<px> h=<px>`; `catpet: mode play=<0|1>`;
  `catpet: windows n=<count>` on every add or remove.

## A6. Settings (SharedPreferences keys = engine camelCase keys)

Shown: `coat`, `scale`, `sound`, `soundVolume`, `yarnEnabled`, `mode`, `reactClicks`, `showOutline`, `showShadow`,
`maxFps`, `extraCats`. Not shown on Android (no meaning on a phone): `renderer`, `lastMonitor`, `cursorOffset`,
`monitorIndex`, `hotkeysEnabled`, `hotkeyModifier`, `reactScroll`, `reactShake`, `clickRipples`, `showBones`,
`petKind`/`vrmModel` (VRM is not ported). Android defaults: `scale 0.5`, `mode "roam"`, `maxFps 60`, extra cats at most
`maxExtraCats` (0 in v1, A8); everything else = `Settings::default()` (`rust/src/config.rs:164`).

## A7. Sound

Reuse the desktop decoder and mixer: the crate declares one module `audio` holding `decode` and `mix` as siblings,
both compiled with `#[path]` from `rust/overlay-native/src/audio/decode.rs` and `mix.rs` (no copy, no edit of
overlay-native; `mix.rs:4` `use super::decode` needs them as siblings). The original MP3s at
`rust/cat-engine/assets/sounds/` come in through `decode.rs:25` (`include_bytes!` resolves from that file). Output: a
Kotlin `AudioTrack` (float PCM, `USAGE_GAME`, `CONTENT_TYPE_SONIFICATION`) on its own thread pulls 10 ms chunks with
`nativeAudioRender`; the render thread forwards each `StepOut.audio` to the mixer (mutex-guarded, the only object two
threads share). An `AudioTrack` that fails to open logs one line and the Sound row shows the PACK step 13 text.

## A8. Tuning data (one file, never literals in code)

`android/app/src/main/assets/tuning.json`, read by Kotlin at service start and passed where needed:
`windowMarginDp 16`, `followReleaseMs 3000`, `playIdleMs 8000`, `longPressMs 500`, `batterySaverFps 15`,
`frameBudgetMs 10` (ms of CPU per frame at 30 fps; the governor scales it to the current interval), `renderScaleCap 1.5`, `renderer auto` (`auto` | `gpu` | `cpu`, below), `maxExtraCats 0`. Every value is `provisional` until phase 5 measures it on
a phone, except the two below, which the Owner confirmed for v1.

- Owner decision on phase 1 (Pixel 4 XL, `progress/1-bench.md`; no px met the D2 half-budget, so the rule gave the lowest
  candidate): `renderScaleCap 1.5` and `maxExtraCats 0` are CONFIRMED for v1, so Android shows ONE cat (the main cat);
  the `extraCats` setting is capped at `maxExtraCats` (A6), i.e. empty in v1.
- Reading of px (phase 1's): px = cat scale x buffer scale. The cap binds the BUFFER scale in A4
  (`min(density, renderScaleCap)`), and the bench px is that product at the cat's own scale.
- Re-measure: the desktop GPU lane is adding a per-pose shape cache to cat-engine render. The fixed geometry cost
  (about 4.7 ms per draw at px 1.0 on the phone) dominates there too, so `renderScaleCap` and `maxExtraCats` are to be
  re-measured with the D2 rule after that cache lands. Not part of phase 2; no value changes until then.

- `renderer` (phase 5, after the CPU path measured ~26-31 ms per frame on little cores): `auto` draws each window on the GPU
  (`android/native/src/gpu`: vello scene, Vulkan wgpu surface from the window's `ANativeWindow`, alpha PreMultiplied or Inherit,
  one device for all windows) and falls back to the tiny-skia path of A4 when Vulkan or vello cannot start or a frame fails
  (logcat `catpet: gpu renderer unavailable ...`, and the `renderer` field of the `nativeProbe` rows); `gpu` has no fallback
  (a failure throws); `cpu` never starts the GPU. The key is optional in the native config (default `auto`), the JNI export
  list is unchanged. A window is on exactly one path at a time: a Vulkan swap chain and `ANativeWindow_lock` cannot share it,
  so a fallback drops every GPU surface first. With the GPU the buffer size still comes from Kotlin's `setFixedSize`
  (read back with `ANativeWindow_getWidth/Height`).

## A9. Versions, signing, artifacts

- `android/ci/build-release.sh <tag>` is the ONE place that maps a tag to versions and passes them to Gradle as
  `-PcatpetVersionCode=<n> -PcatpetVersionName=<s>`; Gradle's defaults without them are `1` / `"0.0.0-dev"`.
- Tag `vMAJOR.MINOR.PATCH` (MAJOR 1-2099, MINOR and PATCH 0-999) -> `versionName "MAJOR.MINOR.PATCH"`,
  `versionCode = MAJOR*1000000 + MINOR*1000 + PATCH` (`v2.2.1` -> 2002001; below Play's 2100000000 cap). Any other
  tag, pre-release suffixes included (`v2.3.0-rc1`), fails with a message naming the tag. The argument `dev` (used by
  `workflow_dispatch`) builds a signed release with versionCode 1 and versionName `0.0.0-dev`.
- Release signing from env `ANDROID_KEYSTORE_PATH`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`,
  `ANDROID_KEY_PASSWORD`; a release build with any of them missing fails (no unsigned or debug-signed fallback).
- Certificate pin: `android/ci/upload-cert.sha256` (public fingerprint, not a secret; env `CATPET_CERT_PIN_FILE`
  overrides the path for the self-test). When the pin file exists, `build-release.sh` fails unless the signed APK's and
  AAB's certificate SHA-256 equal it.
- 16 KB pages: `build-release.sh` fails unless `zipalign -c -P 16 4` passes on the APK and every `.so` has LOAD
  alignment `0x4000` (`llvm-readelf -lW`).
- Artifacts: `CatCursorPet-Android-<versionName>.apk` (both ABIs, sideload) and `CatCursorPet-Android-<versionName>.aab`
  (Play), attached to the same GitHub release as the desktop builds.
