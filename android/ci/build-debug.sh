#!/usr/bin/env bash
# Phase 2 Accept (plans/android-overlay-pet/phase-2-contract.md): contract check, debug APK build, ABI libs inside the APK.
# Exits 0 or 1; on 1 the last line says why (AX-01).
#   bash android/ci/build-debug.sh
# Env: ANDROID_HOME (or ANDROID_SDK_ROOT)  Android SDK; the NDK is read from android/gradle.properties (catpet.ndkVersion).
#      CARGO_TARGET_DIR  cargo build dir (default android/native/target).
#      CATPET_NO_MISE=1  call plain `cargo` instead of `mise x rust@1.100.1 -- cargo`.
#      GRADLE_USER_HOME  Gradle cache (default ~/.gradle).
set -uo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
die() { echo "build-debug: FAIL: $*" >&2; exit 1; }

contract="$repo/plans/android-overlay-pet/contract.md"
[ -f "$contract" ] || die "contract.md missing at $contract"
if grep -n '<- phase 1' "$contract" >&2; then die "contract.md still holds an unfilled '<- phase 1' value"; fi

[ -n "${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}" ] || die "set ANDROID_HOME to the Android SDK"
export ANDROID_HOME=${ANDROID_HOME:-$ANDROID_SDK_ROOT}

"$repo/android/gradlew" -p "$repo/android" :app:assembleDebug || die "gradle :app:assembleDebug failed"

apk="$repo/android/app/build/outputs/apk/debug/app-debug.apk"
[ -f "$apk" ] || die "no APK at $apk"
listing=$(unzip -l "$apk") || die "cannot read $apk"
for abi in arm64-v8a x86_64; do
  echo "$listing" | grep -q "lib/$abi/libcat_engine_android.so" || die "APK has no lib/$abi/libcat_engine_android.so"
done
echo "build-debug: OK $apk"
