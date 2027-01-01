#!/usr/bin/env bash
# Phase 6 accept (plans/story-mode): the workspace builds and every Story test passes, ending with the headless-Sway pickup click.
# Stops at the first failure. CARGO_BUILD_JOBS caps the parallel build jobs (default: half the CPUs).
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
MANIFEST="$REPO/rust/Cargo.toml"
CARGO=(cargo)
if command -v mise >/dev/null 2>&1; then CARGO=(mise x rust@1.100.1 -- cargo); fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$(( $(nproc) / 2 ))}"

step() { echo "== $* =="; }

step "workspace build"
"${CARGO[@]}" build --manifest-path "$MANIFEST" --workspace

step "story-model"
"${CARGO[@]}" test --manifest-path "$MANIFEST" -p story-model

step "story_wire (main crate)"
"${CARGO[@]}" test --manifest-path "$MANIFEST" -p cat_cursor_pet story_wire::

step "story_engine"
"${CARGO[@]}" test --manifest-path "$MANIFEST" -p cat-engine --test story_engine

step "story_render"
"${CARGO[@]}" test --manifest-path "$MANIFEST" -p cat-engine --test story_render

step "behaviour_trace (Sandbox guard)"
"${CARGO[@]}" test --release --manifest-path "$MANIFEST" -p cat-engine --test behaviour_trace

step "protocol_test"
"${CARGO[@]}" test --manifest-path "$MANIFEST" -p overlay-native --test protocol_test

step "pickup-click (headless Sway)"
target="${CARGO_TARGET_DIR:-$REPO/rust/target}"
"${CARGO[@]}" build --manifest-path "$MANIFEST" -p overlay-native
click=$("${CARGO[@]}" test --manifest-path "$MANIFEST" -p overlay-native --test fixtures --no-run --message-format=json 2>/dev/null |
  python3 -c 'import sys,json
for l in sys.stdin:
    try: m=json.loads(l)
    except Exception: continue
    if m.get("executable") and m.get("target",{}).get("name")=="fixtures": print(m["executable"])' | tail -1)
[ -x "$click" ] || { echo "fixture client not built" >&2; exit 1; }
CATPET_BIN="$target/debug/CatCursorPetNative" CATPET_CLICK_BIN="$click" \
  bash "$REPO/tools/sway-headless/run.sh" --output 1920x1080 -- bash "$REPO/rust/overlay-native/tests/fixtures/pickup-click.sh"

echo "phase 6 accept: OK"
