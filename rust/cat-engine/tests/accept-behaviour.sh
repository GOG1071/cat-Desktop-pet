#!/usr/bin/env bash
# Phase 3 accept: trace replay (C4.4, 120 runs), clip samples vs the JS (C4.3), step p95 per cat (C4.6).
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
MANIFEST="$REPO/rust/Cargo.toml"
CARGO=(cargo)
if command -v mise >/dev/null 2>&1; then CARGO=(mise x rust@1.100.1 -- cargo); fi
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "== trace replay (6 scenarios x 20 seeds, release) =="
"${CARGO[@]}" test --release --manifest-path "$MANIFEST" -p cat-engine --test behaviour_trace trace_replay -- --nocapture

echo "== clips vs www/engine/clips.js (1e-9) =="
cat > "$TMP/dump-clips.cjs" <<'JS'
const path = process.argv[3];
const CP = require(path + 'pose.js'); const CC = require(path + 'clips.js');
const flat = (p) => { const o = []; for (const k in p) for (const c in p[k]) o.push(p[k][c]); return o; };
const out = {};
for (const n of CC.names) {
  const c = CC.clips[n]; out[n] = [];
  for (let i = 0; i <= 60; i++) out[n].push(flat(c.pose(i / 60, -0.7)));
}
out.sits = CC.SITS.map((f) => { const a = []; for (let i = 0; i <= 60; i++) a.push(flat(f(i / 60))); return a; });
out.stretchAt = []; for (const h of [0, 18, 40]) for (let i = 0; i <= 60; i += 3) out.stretchAt.push(flat(CC.stretchAt(i / 60, h)));
out.stretches = ['arch', 'back', 'yawn'].map((k) => { const a = []; for (let i = 0; i <= 60; i++) a.push(flat(CC.STRETCHES[k](i / 60))); return a; });
require('fs').writeFileSync(process.argv[2], JSON.stringify(out));
JS
if command -v bun >/dev/null 2>&1; then JS_RUN=(bun); else JS_RUN=(node); fi
"${JS_RUN[@]}" "$TMP/dump-clips.cjs" "$TMP/clips.json" "$REPO/www/engine/"
CLIPS_JSON="$TMP/clips.json" "${CARGO[@]}" test --release --manifest-path "$MANIFEST" -p cat-engine --test behaviour_trace clips_match_js -- --ignored --nocapture

echo "== step budget (8 cats, release) =="
"${CARGO[@]}" test --release --manifest-path "$MANIFEST" -p cat-engine --test behaviour_trace step_budget -- --ignored --nocapture

echo "ACCEPT-BEHAVIOUR OK"
