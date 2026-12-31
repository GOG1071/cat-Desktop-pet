#!/usr/bin/env bash
# Kotlin side of the Android app: JVM unit tests and lint, no device (plan verification topology, lane app).
# Exits 0 or 1; on 1 the last line says why (AX-01).
#   bash android/ci/test-app.sh
# Env: ANDROID_HOME (or ANDROID_SDK_ROOT)  Android SDK. CARGO_TARGET_DIR / CATPET_NO_MISE: as build-debug.sh.
set -uo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
[ -n "${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}" ] || { echo "test-app: FAIL: set ANDROID_HOME to the Android SDK" >&2; exit 1; }
export ANDROID_HOME=${ANDROID_HOME:-$ANDROID_SDK_ROOT}
"$repo/android/gradlew" -p "$repo/android" :app:testDebugUnitTest :app:lintDebug || { echo "test-app: FAIL: gradle tests or lint failed" >&2; exit 1; }
echo "test-app: OK"
