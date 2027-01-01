#!/usr/bin/env bash
# Phase 2 accept (plans/story-mode): the whole story-model test suite in one run; exits with cargo's code.
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
CARGO=(cargo)
if command -v mise >/dev/null 2>&1; then CARGO=(mise x rust@1.100.1 -- cargo); fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$(( $(nproc) / 2 ))}"
exec "${CARGO[@]}" test --manifest-path "$REPO/rust/Cargo.toml" -p story-model
