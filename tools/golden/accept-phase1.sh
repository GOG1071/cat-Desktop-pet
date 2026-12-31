#!/usr/bin/env bash
# Phase 1 Accept (plans/native-linux-renderer/phase-1-contract-baseline.md):
#   bash tools/golden/accept-phase1.sh            check everything that is committed
#   bash tools/golden/accept-phase1.sh --regen    regenerate dumps, goldens, traces and extents first (minutes)
# Honours CARGO_TARGET_DIR. Cargo runs through `mise x rust@1.100.1` when mise is installed (this machine has no global rust).
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
cd "$repo"
fail=0
step() { printf '\n== %s\n' "$*"; }
bad() { echo "FAIL: $*" >&2; fail=1; }
cargo_() { if command -v mise >/dev/null 2>&1 && [ -z "${CATPET_NO_MISE:-}" ]; then mise x rust@1.100.1 -- cargo "$@"; else cargo "$@"; fi; }

if [ "${1:-}" = "--regen" ]; then
  step "regenerate (tools/golden)"
  (cd tools/golden && bun install --frozen-lockfile >/dev/null && bun dump-assets.mjs && bun render-goldens.mjs && bun trace-behaviour.mjs && bun extents.mjs && bun render-goldens.mjs --bench)
fi

step "contract_test + dep_smoke (cat-engine)"
(cd rust && nice cargo_ test --locked -p cat-engine --test contract_test --test dep_smoke) || bad "cat-engine tests"

step "dep_smoke (overlay-native)"
(cd rust && nice cargo_ test --locked -p overlay-native --test dep_smoke) || bad "overlay-native dep_smoke"

step "dump-assets --check (www/ still matches the dumps)"
(cd tools/golden && bun install --frozen-lockfile >/dev/null && bun dump-assets.mjs --check) || bad "asset dumps drifted from www/"

step "reference data present"
need() { [ -s "$1" ] && echo "ok  $1" || bad "missing or empty: $1"; }
g=rust/cat-engine/tests
need $g/golden/manifest.json; need $g/golden/extents.json; need $g/golden/js-draw-time.json
need $g/golden/toast/toast_shown.png; need $g/golden/toast/toast_bg.png; need $g/golden/toast/toast.json
need $g/traces/manifest.json; need rust/cat-engine/assets/coats.json; need rust/cat-engine/assets/sounds/loops.json
for f in tools/sway-headless/run.sh tools/sway-headless/cpu.sh tools/sway-headless/capture-toast.sh; do [ -x "$f" ] && echo "ok  $f" || bad "not executable: $f"; done

step "run.sh brings up a private headless Sway"
tools/sway-headless/run.sh --output 1280x720 -- bash -c 'swaymsg -t get_outputs | grep -q "\"width\": 1280" && echo "ok  HEADLESS-1 1280x720"' || bad "run.sh"

step "baseline.md has all three sections with numbers"
b=plans/native-linux-renderer/baseline.md
need $b
for s in '(a)' '(b)' '(c)'; do grep -q "^## $s" $b && echo "ok  section $s" || bad "baseline.md has no section $s"; done
n=$(grep -c '^| TOTAL |' $b || true)
[ "$n" -ge 5 ] && echo "ok  $n TOTAL rows (a:1, b:4; c adds one when the user's app was running)" || bad "baseline.md has $n TOTAL rows, expected at least 5"
sed -n '/^## (c)/,$p' $b | grep -qE '^\| TOTAL \||^No sample was possible' && echo "ok  (c) has a sample or says why not" || bad "baseline.md (c) has neither a sample nor the reason"

echo
if [ "$fail" -eq 0 ]; then echo "PHASE 1 ACCEPT: PASS"; else echo "PHASE 1 ACCEPT: FAIL" >&2; exit 1; fi
