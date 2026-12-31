# Phase 3: Behaviour port (lane behaviour)

Lane: behaviour
Depends-on: 1
Steps: lane-decides
AI wall-clock: 9 h
Owns: `rust/cat-engine/src/behaviour/`, `rust/cat-engine/src/world.rs`
Creates: `rust/cat-engine/tests/behaviour_trace.rs`, `rust/cat-engine/benches/step_bench.rs`, `rust/cat-engine/tests/accept-behaviour.sh`, `plans/native-linux-renderer/progress/2-behaviour.md`
Accept: `bash rust/cat-engine/tests/accept-behaviour.sh`
Tree node: `tree/2-behaviour.md`

## Goal

Replace the stub bodies with every behaviour the JS has, in f64, producing `StepOut` (C2) that matches the phase-1
traces (C4.3, C4.4). `World` never draws; it emits a sorted `Frame`.

- Clips (`www/engine/clips.js`): `seq` :26, gait `foot()` :93-128, table :624-642.
- Controller (`www/engine/controller.js`): states :229-230, tuning :57-76 (`sitAfter` 1 s and `sleepAfter` 2.2 s at
  :74, used at :636 and :532), sit weights :245-247, paw-reach hotspot :12-17.
- `World` = `www/pet-app.js` orchestration: frame step and dt clamp (:1113-1120); surface size and resize from
  `HostCmd::Resize` (`onResize` :1206-1222: `setBounds`, yarn bounds, `centerOnSpawn`), `centerOnSpawn`, `spawnSpot`,
  `nearMain`, `placePet` (:1224-1263); pets and extra cats (`{coat,mode,scale}` or string); follow with
  `cursorOffset` (:1012); drag stretch (:1412, :1506-1517); roam choice (:957-1000, yarn band only when
  `yarnEnabled`, `ROAM_NAP_MS` :795); yarn physics and `yarnAt` pick (:111-400, :683, :713-732, :1537, :1549) with the
  `d:` flag bits (:1517-1531); reactions and ripples (:544, :1184, :1526-1592); `v:` = meow on every cat (:1593-1598);
  monitor mapping (`toLocal` :1004-1010, `b:` :1600-1609); the `{silent,config}` and `{action,payload}` envelopes
  (:1297-1410); toast state (:99-105, :1350-1362); depth sort (:1190-1202); dirty boxes (`CAT_BOX`, yarn `box2`,
  ripple, toast); yarn message (:1053-1066).
- Social (`www/pet-social.js`): `SOCIAL_CHANCE` :20, `NAP_JOIN_CHANCE` :21, `WEIGHTS` :24, `tryStart` :263, `tryNap`
  :283, `step` :294.
- Sound (`www/pet-app.js:401-533`) -> `AudioFrame`: loops purr/roll/sleep evaluated every frame from cat states
  (:523-528, sleep cut at 14 s), one-shots with `vary` applied here in RNG order (:459, :499-500), `fall` stopped on a
  state change (:511-521), `hush` (:488-489), master gain and `enabled` (:419, :524).

Tests: `behaviour_trace.rs` replays C4.4 (120 runs) and C4.3. `step_bench.rs` (release) prints p50/p95 `World::step` per
cat with 8 cats; `accept-behaviour.sh` runs both and FAILS above 0.05 ms p95 per cat (C4.6). Progress notes to
`progress/2-behaviour.md`. Never touches `src/render/`, `src/lib.rs`, `src/contract.rs`. Ends at "branch pushed" (D7).
