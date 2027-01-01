#!/usr/bin/env bash
# Acceptance of phase 4 (native Wayland host): the protocol, compose and audio tests, then a smoke in a private headless
# Sway (tools/sway-headless/run.sh: own XDG_RUNTIME_DIR, dbus and Sway socket; never the user's session).
set -u
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
cd "$repo/rust" || exit 2
cargo_cmd() { if command -v mise >/dev/null 2>&1; then nice mise x rust@1.100.1 -- cargo "$@"; else nice cargo "$@"; fi; }
fail() { echo "ACCEPT-HOST FAIL: $*" >&2; exit 1; }

echo "== unit tests"
cargo_cmd test -p overlay-native --test protocol_test --test compose_test --test audio_test 2>&1 | tee "${TMPDIR:-/tmp}/accept-host-unit.log" | grep -E "^test result|FAILED|^error"
[ "${PIPESTATUS[0]}" = 0 ] || fail "unit tests (log: ${TMPDIR:-/tmp}/accept-host-unit.log)"

echo "== build binary and fixture client"
cargo_cmd build -p overlay-native 2>&1 | tail -2
target=${CARGO_TARGET_DIR:-$repo/rust/target}
bin="$target/debug/CatCursorPetNative"
[ -x "$bin" ] || fail "no binary at $bin"
click=$(cargo_cmd test -p overlay-native --test fixtures --no-run --message-format=json 2>/dev/null |
  python3 -c 'import sys,json
for l in sys.stdin:
    try: m=json.loads(l)
    except Exception: continue
    if m.get("executable") and m.get("target",{}).get("name")=="fixtures": print(m["executable"])' | tail -1)
[ -x "$click" ] || fail "fixture client not built"

echo "== headless Sway smoke"
export CATPET_BIN="$bin" CATPET_CLICK_BIN="$click" CATPET_FIXTURES="$here/fixtures"
bash "$repo/tools/sway-headless/run.sh" --output 1920x1080 --output 1280x720 -- bash "$here/fixtures/smoke.sh"
rc=$?
[ $rc = 0 ] || fail "smoke exited $rc"

echo "== headless Sway: a click on the yarn reaches the engine"
bash "$repo/tools/sway-headless/run.sh" --output 1920x1080 -- bash "$here/fixtures/yarn-click.sh"
[ $? = 0 ] || fail "yarn-click"
echo "== headless Sway: a click on a Story pickup reaches the engine (yarn off)"
bash "$repo/tools/sway-headless/run.sh" --output 1920x1080 -- bash "$here/fixtures/pickup-click.sh"
[ $? = 0 ] || fail "pickup-click"
echo "ACCEPT-HOST OK"
