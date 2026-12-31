# Phase 6: Signed AAB + APK in the release workflow (serial)

Lane: serial
Depends-on: 5
AI wall-clock: 2 h
pack: docs/review/android-overlay-pet
Owns: `.github/workflows/release.yml`, `android/app/build.gradle.kts`
Creates: `android/ci/build-release.sh`, `android/ci/verify-release-build.sh`
AX: AX-01 build-release.sh takes the tag (or `dev`) as its one argument and prints the two artifact paths
Accept: `bash android/ci/verify-release-build.sh`

## Goal

`release.yml` gets an `android` job on `ubuntu-24.04` (no new runner type; the unavailable macOS runner does not touch
it), added to the `release` job's `needs` (`release.yml:111`) so its two files land in the same `gh release create`
(`release.yml:121`) through the existing `upload-artifact` / `download-artifact merge-multiple` pattern (`:114-115`).
The artifact names are PACK step 1. Opens PR 2, which stays open until phase 7's dry run is green.

## Steps

1. `android/app/build.gradle.kts`: release `signingConfig` from the A9 env vars; fail when any is missing.
2. `android/ci/build-release.sh <tag|dev>`: the A9 tag mapping and range check, `./gradlew -p android
   -PcatpetVersionCode=.. -PcatpetVersionName=.. :app:assembleRelease :app:bundleRelease`, rename to the A9 names, the
   certificate pin and the 16 KB checks (A9). CI and local runs use this one script (no second copy of the steps in YAML).
3. The job: checkout, `actions/setup-java` (temurin 17), `android-actions/setup-android` with the NDK from
   `android/gradle.properties`, Rust 1.100.1 with the two Android targets, `cargo install cargo-ndk --locked`, rust
   cache, decode `ANDROID_KEYSTORE_BASE64` to `$RUNNER_TEMP`, `build-release.sh "$GITHUB_REF_NAME"` on tags and
   `build-release.sh dev` on `workflow_dispatch`, `upload-artifact`.
4. `verify-release-build.sh` (local self-test, throwaway keystore made with `keytool` in a temp dir, never committed):
   - `build-release.sh v9.8.7` passes; `apksigner verify --print-certs` SHA-256 equals the throwaway cert;
     `jarsigner -verify` passes on the AAB; `aapt2 dump badging` shows versionCode 9008007 and versionName 9.8.7;
   - fails as it must: tag `v9.8`, tag `v1.0.1000`, tag `v2.3.0-rc1`, `ANDROID_KEY_PASSWORD` unset, and a pin file
     (`CATPET_CERT_PIN_FILE`) holding a different fingerprint (wrong-cert case);
   - `release.yml` `release` job `needs` lists `android`.
   Exits 1 on any miss. Tools from `$ANDROID_HOME/build-tools/<newest>/` (not on PATH here).
