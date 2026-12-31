# Phase 4: Android app (lane app)

Lane: app
Depends-on: 2
Steps: lane-decides
AI wall-clock: 6 h
pack: docs/review/android-overlay-pet
Owns: `android/app/build.gradle.kts`, `android/app/src/main/AndroidManifest.xml`, `android/ci/test-app.sh`
Creates: `android/app/src/main/java/com/catcursorpet/app/`, `android/app/src/main/res/`, `android/app/proguard-rules.pro`, `android/app/src/test/java/com/catcursorpet/app/GestureClassifierTest.kt`, `android/app/src/test/java/com/catcursorpet/app/SettingsMappingTest.kt`, `android/app/src/test/java/com/catcursorpet/app/JniSurfaceTest.kt`
Accept: `bash android/ci/test-app.sh`

## Goal

The Kotlin host per `contract.md` A2 (Kotlin side), A3 (gesture classification), A4, A5, A6, A7 (AudioTrack side),
built from the review pack `docs/review/android-overlay-pet/PACK.md` (screens, exact words, states): build what the pack
says; where it is silent, report it to the lead, never invent. Never edits `android/native/**` or `contract.md`.

## Parts

- `MainActivity` + androidx.preference settings screen (A6), the permission flow (overlay permission via
  `Settings.ACTION_MANAGE_OVERLAY_PERMISSION` with the package URI, Play's required route; `POST_NOTIFICATIONS` on 33+),
  "Start cats" / "Stop cats"; every string in `res/values/strings.xml`, copied from PACK.
- `PetService` (specialUse FGS, A5, Hide/Show/Stop, the debug `autostart` extra and `catpet` log lines),
  `OverlayWindows` (A4: per-item windows, margin, hysteresis, play-mode window and chip), `GestureClassifier`
  (DOWN/MOVE/UP/LONG/double tap, pure Kotlin), `FrameLoop` (Choreographer, fps cap, battery saver, screen on/off),
  `SoundOut` (AudioTrack pull thread).
- `proguard-rules.pro`: keep `NativeEngine` and its `external` methods (R8 is on for release).
- Tests (lean, D7): `GestureClassifierTest` (tap vs long press vs drag vs double tap at the thresholds),
  `SettingsMappingTest` (preferences -> config JSON with only A6 keys and the Android defaults), `JniSurfaceTest`
  (`NativeEngine` external names = `android/native/jni-exports.txt`). `lintDebug` catches manifest and
  foreground-service-type mistakes. Words are not unit-tested (lean-tests rule); phase 5's device smoke and the
  pack-vs-build check cover them.
- `test-app.sh` may be tightened by this lane (it owns it now), never loosened.
- Ends at "branch pushed, report to the lead" (D5).
