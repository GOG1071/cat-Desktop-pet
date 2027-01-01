#!/usr/bin/env bash
# Phase 1 accept (plans/story-mode): the workspace builds, the contract stubs hold, Sandbox behaviour is unchanged.
# Stops at the first failure. CARGO_BUILD_JOBS caps the parallel build jobs (default: half the CPUs).
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
MANIFEST="$REPO/rust/Cargo.toml"
CARGO=(cargo)
if command -v mise >/dev/null 2>&1; then CARGO=(mise x rust@1.100.1 -- cargo); fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$(( $(nproc) / 2 ))}"

step() { echo "== $* =="; }

step "workspace build (main, overlay-gtk4, overlay-native, cat-engine, story-model)"
"${CARGO[@]}" build --manifest-path "$MANIFEST" --workspace

step "story-model has no GUI or engine dependency"
if "${CARGO[@]}" tree --manifest-path "$MANIFEST" -p story-model | grep -qE 'tao|wry|tray-icon|cat-engine'; then
  echo "story-model pulls in a GUI or engine crate" >&2
  exit 1
fi

step "many_cats (no cat limit)"
"${CARGO[@]}" test --manifest-path "$MANIFEST" -p cat-engine --test many_cats -- --nocapture

step "contract_test"
"${CARGO[@]}" test --manifest-path "$MANIFEST" -p cat-engine --test contract_test

step "behaviour_trace (Sandbox unchanged)"
"${CARGO[@]}" test --manifest-path "$MANIFEST" -p cat-engine --test behaviour_trace

step "protocol_test (ready caps)"
"${CARGO[@]}" test --manifest-path "$MANIFEST" -p overlay-native --test protocol_test

step "overlay-native compiles with StepOut.story_out"
"${CARGO[@]}" test --manifest-path "$MANIFEST" -p overlay-native --no-run

step "config::tests (Sandbox settings.json unchanged)"
"${CARGO[@]}" test --manifest-path "$MANIFEST" -p cat_cursor_pet config::tests::sandbox_settings_roundtrip

step "data and shims"
jq -e .types "$REPO/rust/cat-engine/assets/story-parts.json" >/dev/null
grep -q storyAction "$REPO/rust/src/assets.rs"
grep -q story_out "$REPO/rust/cat-engine/src/contract.rs" "$REPO/rust/overlay-native/src/engine.rs"
[ -s "$REPO/rust/cat-engine/tests/fixtures/story-protocol.jsonl" ]

echo "phase 1 accept: OK"
