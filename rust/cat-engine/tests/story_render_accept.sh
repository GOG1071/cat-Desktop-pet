#!/usr/bin/env bash
# Phase 4 Accept (plans/story-mode/phase-4-engine-render.md): the Story render tests, and the render goldens and extents
# (which prove the cat drawing is unchanged).
# Honours CARGO_TARGET_DIR and CATPET_NO_MISE; cargo runs through `mise x rust@1.100.1` when mise is installed.
set -uo pipefail
repo=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$repo/rust"
fail=0
step() { printf '\n== %s\n' "$*"; }
cargo_() { if command -v mise >/dev/null 2>&1 && [ -z "${CATPET_NO_MISE:-}" ]; then nice mise x rust@1.100.1 -- cargo "$@"; else nice cargo "$@"; fi; }

for t in story_render render_golden render_extents; do
  step "$t"
  if [ "$t" = render_golden ]; then extra="--test-threads=1"; else extra=""; fi
  cargo_ test --locked -j "${CATPET_JOBS:-5}" -p cat-engine --test "$t" -- $extra || { echo "FAIL: $t" >&2; fail=1; }
done

echo
if [ "$fail" = 0 ]; then echo "ACCEPT STORY RENDER: OK"; else echo "ACCEPT STORY RENDER: FAIL"; fi
exit "$fail"
