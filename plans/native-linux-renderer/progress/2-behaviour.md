# Progress: 2-behaviour (phase 3, lane native-p3)

Branch `feat/native-phase3`, remote `fork`. Done; `bash rust/cat-engine/tests/accept-behaviour.sh` exits 0.

- [x] chan/clips: all clips, 5 sits, stretches at 61 samples equal the JS within 1e-9 (worst 7.1e-15).
- [x] controller, shake, yarn, sound, social, roam/fetch/follow, host bridge (`behaviour/`), `World` (`world.rs`).
- [x] Trace replay: 120/120 runs match (2001 transitions, 100 sound starts, 24000 sample rows, 0.5 px).
- [x] Step budget: p95 about 0.003 ms per cat with 8 cats (budget 0.05 ms), release.
- [x] Deliberate break: ROAM_TROT_CHANCE 0.4 -> 0.45 gave 8 of 120 runs diverging (red); restored.

Deviations (flagged in the PR):
- `benches/step_bench.rs` not created: a bench needs `[[bench]] harness = false` in `Cargo.toml`, which this lane does not own.
  The same p50/p95 measurement is the ignored test `step_budget` in `tests/behaviour_trace.rs`, run by the accept script.
- `World::probe()` (extra pub method, test hook) added to read cat and ball state in the replay.
- No committed clip-sample reference exists from phase 1; the accept script dumps one from `www/engine/clips.js` with bun/node.
- Not ported: calm/reducedMotion branches (never on in the app), VRM, `attach`, `pointerLeave`.
- A roam chase whose target cat was removed (extraCats shrunk) ends the chase; the JS keeps chasing the orphaned ball.
