# Phase 3: Engine behaviour for Story: pickups, catching, spec coats, events (lane engine)

Lane: engine
Depends-on: 1
AI wall-clock: 5 h
Owns: `rust/cat-engine/src/behaviour/`
Creates: `rust/cat-engine/tests/story_engine.rs`, `rust/cat-engine/tests/story-engine-accept.sh`
Accept: `bash rust/cat-engine/tests/story-engine-accept.sh`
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
   an unknown base draws the default coat with a `log` line, so engine pet `i` stays story cat `i` (D8). An entry with a `spec` bypasses `coat_known` (`world.rs:20`, used at `host.rs:178` and `:221`, and it rejects `spec:` keys): the check is `spec.is_some() || coat_known(c)`, and a failed `coat_key_for_spec` falls back to the base as above. This lane does not edit `world.rs`. `Pet.speed`
   (default 1.0) scales walk/run goal speeds and the gait clip rate.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_engine story_keeps_indexes_and_speed`
   (an unknown base in the middle of 4 story cats keeps 4 pets in order; a cat whose `spec` key is not in the built-in table keeps its slot and draws its registered key, or the base when registration fails; speed 0.6 travels 60 % +-5 % of the
   distance of speed 1.0 on one goal leg: the time one roam goal leg takes at speed 0.6 is 1/0.6 of that at 1.0, +-5 %, same seed).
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
   movement (`Fetch`, `behaviour/types.rs:88`; it chases the pet's own yarn (`roam.rs:77-84`), so it gains an optional target point that the catcher sets), and within reach (paw hotspot distance < r + 20 px) plays the
   `Pounce` clip at the pickup and emits `caught` by its index. A catcher that falls asleep or is grabbed gives up;
   the pickup stays for the user until it expires. A user click on the same frame wins (checked first).
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_engine cat_catches_before_expiry`
   (seeded: a roaming catcher 600 px away catches a dropped pickup before it expires).
5. Events: `social.rs` `add_act` (:166) pushes `act` with the kind and the cats. `Act.cats` holds PET IDS (`social.rs:32`,
   `Vec<u32>`, from the monotonic `next_pet_id`, `app.rs:43`), not indexes; every emitted `cats` entry goes through
   `pidx(id)` (`app.rs:36`), and an id with no pet is dropped. User interaction has only
   these sources today, so these are the hook points: `drag` on cat 0 when the Follow left-drag turns active
   (`host.rs:481-487`, the `grab` call) and on pet `q` in `grab_yarn` (:348); `poke` on cat 0 for a Follow press
   anywhere on the desktop (`fast_down`, :539-545: no hit test, the cat follows the cursor) and on pet `q` for the right-button yarn swat (:519-528). Extras have no other user
   interaction, so they earn interaction happiness only through yarn play; cat 0 only in Follow mode. Events go to
   `World.story_out` (phase 1 field), which `finish_out` moves into `StepOut.story_out` for the host (phase 1 step 8,
   phase 6 step 1). Nothing is pushed while `story` is off.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_engine fixture_shapes` (feeds every
   `in` line of `tests/fixtures/story-protocol.jsonl`, asserts every emitted line matches an `out` shape, and that a
   Sandbox config emits nothing) and `... act_cats_are_indexes` (the main cat is always id 0 at index 0 (`world.rs:79,93`); after a config with 2 extras, one with none and one
   with 2 again, the extras have ids 3 and 4 at indexes 1 and 2; a greet between them emits `cats:[1,2]`) and `... user_drag_and_poke_emit` (Follow: a press emits one `poke` for cat 0, a
   drag past 10 px one `drag`; a yarn grab on pet 1 emits `drag` with `cats:[1]`, a swat `poke`; Roam or Sleep: a
   click on cat 0 emits none; `story` off: none).
6. Frame and damage: `story::frame_items` (the phase-1 hook in `world.rs`) adds one `Item::Pickup` per live pickup to
   the sorted frame (depth by y like yarn, `world.rs:245-257`) and its box to the dirty boxes. This lane does not edit
   `world.rs`.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_engine pickup_in_frame` (a live
   pickup appears as `Item::Pickup` with its box in the damage list; none after it expires).

`story-engine-accept.sh` runs `story_engine` and `behaviour_trace` (the Sandbox guard) and exits non-zero if either
fails.

## Rollback

All Story code sits behind `cfg.story`; reverting the lane's commits restores the phase-1 engine exactly (the trace
test proves the Sandbox half either way).
