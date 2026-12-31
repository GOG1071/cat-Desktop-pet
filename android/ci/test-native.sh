#!/usr/bin/env bash
# Rust side of the Android app: host contract test, Android build, and the JNI export check (contract A2).
# Exits 0 or 1; on 1 the last line names every failed step (AX-01). Red until phase 3 implements the crate.
#   bash android/ci/test-native.sh
# Env: ANDROID_HOME (or ANDROID_SDK_ROOT)  Android SDK; the NDK comes from android/gradle.properties (catpet.ndkVersion).
#      CARGO_TARGET_DIR  cargo build dir (default android/native/target).
#      CATPET_NO_MISE=1  call plain `cargo` instead of `mise x rust@1.100.1 -- cargo`.
set -uo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
cargo_() { if command -v mise >/dev/null 2>&1 && [ -z "${CATPET_NO_MISE:-}" ]; then nice mise x rust@1.100.1 -- cargo "$@"; else nice cargo "$@"; fi; }
fail=()
manifest="$repo/android/native/Cargo.toml"

sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}
[ -n "$sdk" ] || { echo "test-native: FAIL: set ANDROID_HOME to the Android SDK" >&2; exit 1; }
ndk_ver=$(sed -n 's/^catpet.ndkVersion=//p' "$repo/android/gradle.properties")
export ANDROID_NDK_HOME="$sdk/ndk/$ndk_ver"
[ -d "$ANDROID_NDK_HOME" ] || { echo "test-native: FAIL: NDK $ndk_ver not found at $ANDROID_NDK_HOME" >&2; exit 1; }

echo "== host tests (contract A3)" >&2
cargo_ test --manifest-path "$manifest" || fail+=("cargo test")

# minSdk 26 (contract A1): the NativeWindow library (libnativewindow) the ndk crate links exists from API 26 on.
min_sdk=26
echo "== android build (arm64-v8a)" >&2
(cd "$repo/android/native" && cargo_ ndk --platform "$min_sdk" -t arm64-v8a build --release) || fail+=("cargo ndk build")

echo "== JNI exports (contract A2)" >&2
target_dir=${CARGO_TARGET_DIR:-$repo/android/native/target}
so="$target_dir/aarch64-linux-android/release/libcat_engine_android.so"
nm="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-nm"
if [ -f "$so" ] && [ -x "$nm" ]; then
  got=$("$nm" -D --defined-only "$so" | awk '{print $3}' | grep '^Java_' | LC_ALL=C sort)
  want=$(grep -v '^[[:space:]]*$' "$repo/android/native/jni-exports.txt" | LC_ALL=C sort)
  if [ "$got" != "$want" ]; then
    diff <(echo "$want") <(echo "$got") >&2 || true
    fail+=("export list differs from jni-exports.txt")
  fi
else
  fail+=("no .so ($so) or llvm-nm to check exports")
fi

if [ ${#fail[@]} -gt 0 ]; then echo "test-native: FAIL: ${fail[*]}" >&2; exit 1; fi
echo "test-native: OK"
