# Phase 3: Engine behaviour for Story: pickups, catching, spec coats, events (lane engine)

Lane: engine
Depends-on: 1
AI wall-clock: 5 h
Owns: `rust/cat-engine/src/behaviour/`
Creates: `rust/cat-engine/tests/story_engine.rs`, `rust/cat-engine/tests/story_engine_accept.sh`
Accept: `bash rust/cat-engine/tests/story_engine_accept.sh`
AX: n/a because the script is a test wrapper only

## Goal

`World` does the on-screen half of Story mode, and only while the config says `"story": true` (contract C2). With
`story` absent the new code paths are not entered and no extra RNG value is drawn, so the Sandbox behaviour traces
(`tests/behaviour_trace.rs`, 6 scenarios x 20 seeds) stay green unchanged (D5). The engine never decides a rule: it
shows what main sends and reports what happened. Watch the existing RNG users: `apply_mode_to` draws `rnd()` when a
cat goes back to roam (`behaviour/app.rs:102`), so no new Sandbox branch may add a draw in `sync_extra_pets` or
`apply_mode_to`.

## Steps and checks

1. Config: `host.rs` reads `story`, top-level `coatSpec` and `speed`, and `extraCats[].spec` / `.speed`. A spec
   becomes a coat key through `cat_engine::coat_key_for_spec` (phase 4 fills it; until then the stub `Err` makes the
   cat draw its `coat` base key, with one `log` line). While `story` is on, `sync_extra_pets` never drops an entry:
   an unknown base draws the default coat with a `log` line, so engine pet `i` stays story cat `i` (D8). `Pet.speed`
   (default 1.0) scales walk/run goal speeds and the gait clip rate.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_engine story_keeps_indexes_and_speed`
   (an unknown base in the middle of 4 story cats keeps 4 pets in order; speed 0.6 travels 60 % +-5 % of the
   distance of speed 1.0 over 5 s of roam, same seed).
2. Pickups (`behaviour/story.rs`): `storyItem` spawns at `x * w` on the top edge; gravity 900 px/s^2, one bounce
   (restitution 0.3), rests on the yarn's ground line, lies 10 s, fades 1 s, then emits `expired`. Radius 14 px x the
   global cat scale. A spawn whose id is already live is ignored. `storyClear` drops all without events.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_engine pickup_expires_once`
3. User catch: on Linux native the input shape (the `y` line) lets the click reach the helper, which forwards
   `d:btn,x,y,2` (`overlay-native/src/protocol.rs:104`). `fast_down` (`host.rs:501`) hit-tests pickups FIRST, for
   button 0 and 1, whatever `yarn_enabled` is (today both yarn branches require it, :512 and :519, and a miss falls
   through to a cat press at :536). A hit marks the pickup caught, emits `caught` by `user`, plays the existing meow
   of the nearest cat, and returns before any cat press. `sync_yarn_hitbox` (:56) adds `pickups` to the `yarn`
   message even when yarn is off or there are no balls, and treats a pickup move like a ball move.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_engine user_click_catches_with_yarn_off`
   (yarn disabled, a press on a pickup emits one `caught` and no cat press; a press beside it emits none).
4. Cat catch: the `catcher` cat, if awake and not dragged, goes to the pickup's landing x with the yarn fetch
   movement (`Fetch`, `behaviour/types.rs:88`), and within reach (paw hotspot distance < r + 20 px) plays the
   `Pounce` clip at the pickup and emits `caught` by its index. A catcher that falls asleep or is grabbed gives up;
   the pickup stays for the user until it expires. A user click on the same frame wins (checked first).
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_engine cat_catches_before_expiry`
   (seeded: a roaming catcher 600 px away catches a dropped pickup before it expires).
5. Events: `social.rs` `add_act` (:166) pushes `act` with the kind and the cat indexes; a user grab of a cat (`drag`)
   and a click reaction (`poke`) push one each. Events go to `World.story_out` (phase 1 field), drained by the host
   after each step (phase 6). Nothing is pushed while `story` is off.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_engine fixture_shapes` (feeds every
   `in` line of `tests/fixtures/story-protocol.jsonl`, asserts every emitted line matches an `out` shape, and that a
   Sandbox config emits nothing).
6. Frame and damage: `story::frame_items` (the phase-1 hook in `world.rs`) adds one `Item::Pickup` per live pickup to
   the sorted frame (depth by y like yarn, `world.rs:245-257`) and its box to the dirty boxes. This lane does not edit
   `world.rs`.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_engine pickup_in_frame` (a live
   pickup appears as `Item::Pickup` with its box in the damage list; none after it expires).

`story_engine_accept.sh` runs `story_engine` and `behaviour_trace` (the Sandbox guard) and exits non-zero if either
fails.

## Rollback

All Story code sits behind `cfg.story`; reverting the lane's commits restores the phase-1 engine exactly (the trace
test proves the Sandbox half either way).
