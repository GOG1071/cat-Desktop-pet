#!/usr/bin/env bash
# Phase 3 accept (Story engine behaviour): the Story tests, then the Sandbox guard (behaviour traces must stay green).
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
MANIFEST="$REPO/rust/Cargo.toml"
CARGO=(cargo)
if command -v mise >/dev/null 2>&1; then CARGO=(mise x rust@1.100.1 -- cargo); fi
JOBS="${CARGO_BUILD_JOBS:-5}"

echo "== story_engine =="
"${CARGO[@]}" test -j "$JOBS" --manifest-path "$MANIFEST" -p cat-engine --test story_engine

echo "== behaviour_trace (Sandbox guard, release) =="
"${CARGO[@]}" test -j "$JOBS" --release --manifest-path "$MANIFEST" -p cat-engine --test behaviour_trace trace_replay -- --nocapture

echo "STORY-ENGINE ACCEPT OK"
