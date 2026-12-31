#!/usr/bin/env bash
# Phase 1 Accept (plans/android-overlay-pet/phase-1-phone-bench.md): build the engine bench for Android, push it to the
# device, run it, print one JSON line per case and write plans/android-overlay-pet/progress/1-bench.json.
# Exits 1 when it cannot build, push or run, or when any case is missing from the output (AX-01).
#   bash android/ci/bench-on-device.sh
# Env: ADB       the adb command (default `adb`; for a GenPlay phone: ADB="gphone adb <lease> <name> --").
#      OUT_JSON  result file (default plans/android-overlay-pet/progress/1-bench.json).
#      BENCH_ROUNDS / BENCH_STEPS  passed to the bench. CARGO_TARGET_DIR is honoured. ANDROID_NDK_HOME defaults to the
#      newest NDK under $ANDROID_HOME/ndk. Cargo runs through `mise x rust@1.100.1` when mise is installed.
set -uo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
ADB=${ADB:-adb}
OUT_JSON=${OUT_JSON:-$repo/plans/android-overlay-pet/progress/1-bench.json}
die() { echo "bench-on-device: $*" >&2; exit 1; }
cargo_() { if command -v mise >/dev/null 2>&1 && [ -z "${CATPET_NO_MISE:-}" ]; then nice mise x rust@1.100.1 -- cargo "$@"; else nice cargo "$@"; fi; }
command -v jq >/dev/null 2>&1 || die "jq is required"

if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}
  ANDROID_NDK_HOME=$(ls -d "$sdk"/ndk/*/ 2>/dev/null | sort -V | tail -1)
  ANDROID_NDK_HOME=${ANDROID_NDK_HOME%/}
fi
[ -d "${ANDROID_NDK_HOME:-}" ] || die "no Android NDK found (set ANDROID_NDK_HOME)"
export ANDROID_NDK_HOME

# shellcheck disable=SC2086
abi=$($ADB shell getprop ro.product.cpu.abi 2>/dev/null | tr -d '\r\n ')
case "$abi" in
  arm64-v8a) triple=aarch64-linux-android ;;
  x86_64) triple=x86_64-linux-android ;;
  *) die "unsupported or unreadable device ABI '$abi' (is the device reachable through: $ADB ?)" ;;
esac

echo "== build ($abi, NDK $(basename "$ANDROID_NDK_HOME"))" >&2
cd "$repo/android/native" || die "android/native missing"
cargo_ ndk -t arm64-v8a -t x86_64 build --release --example phone_bench >&2 || die "cargo ndk build failed"
target_dir=${CARGO_TARGET_DIR:-$repo/android/native/target}
bin="$target_dir/$triple/release/examples/phone_bench"
[ -x "$bin" ] || die "built binary not found at $bin"

remote=/data/local/tmp/phone_bench
# shellcheck disable=SC2086
$ADB push "$bin" "$remote" >&2 || die "adb push failed"
# shellcheck disable=SC2086
$ADB shell chmod 755 "$remote" >&2 || die "adb chmod failed"

prop() { $ADB shell getprop "$1" 2>/dev/null | tr -d '\r'; } # shellcheck disable=SC2086
device=$(jq -n --arg model "$(prop ro.product.model)" --arg manufacturer "$(prop ro.product.manufacturer)" \
  --arg android "$(prop ro.build.version.release)" --arg sdk "$(prop ro.build.version.sdk)" --arg abi "$abi" \
  --arg soc "$(prop ro.soc.model)" --arg soc_mfr "$(prop ro.soc.manufacturer)" --arg board "$(prop ro.board.platform)" --arg hw "$(prop ro.hardware)" \
  '{model:$model,manufacturer:$manufacturer,android:$android,sdk:$sdk,abi:$abi,soc:$soc,soc_manufacturer:$soc_mfr,board:$board,hardware:$hw}')

echo "== run" >&2
raw=$(mktemp)
trap 'rm -f "$raw"' EXIT
# shellcheck disable=SC2086
$ADB shell "BENCH_ROUNDS=${BENCH_ROUNDS:-40} BENCH_STEPS=${BENCH_STEPS:-600} $remote" | tr -d '\r' > "$raw"
rc=${PIPESTATUS[0]}
[ "$rc" = 0 ] || die "bench exited $rc on the device"
grep '^{' "$raw"

# every px x cats draw case and both step cases must be present
missing=0
for px in 1 1.5 2 2.75 3.5; do
  for cats in 1 4; do
    jq -e --argjson px "$px" --argjson c "$cats" -s 'any(.[]; .case=="draw" and .px==$px and .cats==$c)' "$raw" >/dev/null 2>&1 \
      || { echo "bench-on-device: missing case draw px=$px cats=$cats" >&2; missing=1; }
  done
done
for cats in 1 4; do
  jq -e --argjson c "$cats" -s 'any(.[]; .case=="step" and .cats==$c)' "$raw" >/dev/null 2>&1 \
    || { echo "bench-on-device: missing case step cats=$cats" >&2; missing=1; }
done
[ "$missing" = 0 ] || exit 1

mkdir -p "$(dirname "$OUT_JSON")"
jq -n --argjson device "$device" --arg date "$(date -u +%Y-%m-%d)" -s '{device:$device,date:$date,cases:(.)}' < <(grep '^{' "$raw") > "$OUT_JSON" 2>/dev/null \
  || jq -s --argjson device "$device" --arg date "$(date -u +%Y-%m-%d)" '{device:$device,date:$date,cases:.}' < <(grep '^{' "$raw") > "$OUT_JSON" \
  || die "could not write $OUT_JSON"
echo "bench-on-device: wrote $OUT_JSON" >&2
