#!/usr/bin/env bash
# Phase 2 Accept (plans/native-linux-renderer/phase-2-render-port.md): the render goldens (cat, yarn, ripple, toast, toast curve,
# missing font), the extents test and the draw budget. Exits non-zero when any fails; the budget (p95 draw_item per cat at the
# README px, 0.35 ms, contract C4.6) is gated by the bench itself and is reported, never loosened here.
#   bash rust/cat-engine/tests/accept-render.sh
# Honours CARGO_TARGET_DIR. Cargo runs through `mise x rust@1.100.1` when mise is installed. The bench is pinned to one core (CATPET_BENCH_CPU, default 2: a P-core on the i5-14600KF; the last cores are slower E-cores).
set -uo pipefail
repo=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$repo/rust"
fail=0
step() { printf '\n== %s\n' "$*"; }
cargo_() { if command -v mise >/dev/null 2>&1 && [ -z "${CATPET_NO_MISE:-}" ]; then nice mise x rust@1.100.1 -- cargo "$@"; else nice cargo "$@"; fi; }

step "render goldens (cat, yarn, ripple, toast, toast curve, missing font)"
cargo_ test --locked --release -p cat-engine --test render_golden -- --nocapture --test-threads=1 || { echo "FAIL: render_golden" >&2; fail=1; }

step "extents (every pose, effect and bubble inside CAT_BOX)"
cargo_ test --locked --release -p cat-engine --test render_extents -- --nocapture || { echo "FAIL: render_extents" >&2; fail=1; }

step "draw budget (release, one core): p95 draw_item per cat at px 1.6 <= 0.35 ms"
pin=""
if command -v taskset >/dev/null 2>&1; then pin="taskset -c "${CATPET_BENCH_CPU:-2}""; fi
bench=$(cargo_ bench --locked -p cat-engine --bench render_bench --no-run --message-format=json 2>/dev/null | sed -n 's/.*"executable":"\([^"]*render_bench[^"]*\)".*/\1/p' | tail -1)
if [ -n "$bench" ] && [ -x "$bench" ]; then
  $pin "$bench" || { echo "FAIL: draw budget missed (see numbers above; report to the root, do not loosen)" >&2; fail=1; }
else
  echo "FAIL: could not build the bench" >&2; fail=1
fi

echo
if [ "$fail" = 0 ]; then echo "ACCEPT RENDER: OK"; else echo "ACCEPT RENDER: FAIL"; fi
exit "$fail"
