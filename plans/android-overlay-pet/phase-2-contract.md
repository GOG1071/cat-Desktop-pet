# Phase 2: Contract and buildable skeletons (serial)

Lane: serial
Depends-on: 1
AI wall-clock: 2 h
pack: none (contract and empty skeletons; no screen yet)
Owns: `plans/android-overlay-pet/contract.md`, `android/native/Cargo.toml`, `android/native/src/lib.rs`
Creates: `android/native/tests/contract_test.rs`, `android/native/jni-exports.txt`, `android/settings.gradle.kts`, `android/build.gradle.kts`, `android/gradle.properties`, `android/gradlew`, `android/gradle/wrapper/gradle-wrapper.properties`, `android/app/build.gradle.kts`, `android/app/src/main/AndroidManifest.xml`, `android/app/src/main/assets/tuning.json`, `android/ci/build-debug.sh`, `android/ci/test-native.sh`, `android/ci/test-app.sh`, `android/.gitignore`
AX: AX-01 each ci script exits 0 or 1 with a one-line reason, AX-10 a usage line names its env vars
Accept: `bash android/ci/build-debug.sh`

## Goal

Freeze every cross-lane decision BEFORE phases 3 and 4 fan out, and give both lanes something that builds.

## Steps

1. Commit `contract.md` rev 1 with phase 1's numbers in A8 (`build-debug.sh` fails while the text `<- phase 1` is
   still in it).
2. `android/native/src/lib.rs`: every A2 export as a stub that throws "not implemented"; `jni-exports.txt` lists the
   A2 export names. `tests/contract_test.rs`: the A3 table as data (gesture in, fast strings out) plus the follow-mode
   override and release; RED until phase 3, for the right reason (unimplemented, not a compile error).
3. Gradle skeleton (AGP and Gradle versions pinned in the wrapper and `android/build.gradle.kts`; take the current
   stable pair from developer.android.com/build/releases/gradle-plugin when writing it), one `app` module, a `cargoNdk`
   Exec task (`cargo ndk -t arm64-v8a -t x86_64 -o build/jniLibs build --release --manifest-path ../native/Cargo.toml`)
   wired before `merge<Variant>JniLibFolders`, `-PcatpetVersionCode` / `-PcatpetVersionName` with defaults `1` /
   `0.0.0-dev` (A9), manifest with the A5 permissions and service declaration, `tuning.json` with A8.
4. `build-debug.sh`: the contract check of step 1, `./gradlew -p android :app:assembleDebug`, then `unzip -l` must list
   `lib/arm64-v8a/libcat_engine_android.so` and `lib/x86_64/libcat_engine_android.so`; exits 1 otherwise.
   `test-native.sh`: `cargo test --manifest-path android/native/Cargo.toml`, `cargo ndk -t arm64-v8a build --release`,
   and the export check against `jni-exports.txt` (A2). `test-app.sh`: `./gradlew -p android :app:testDebugUnitTest
   :app:lintDebug`.
