# Phase 1: Contract stubs, game-mode setting, cat cap removal (serial)

Lane: serial
Depends-on: none
AI wall-clock: 2.5 h
Owns: `rust/Cargo.toml`, `rust/Cargo.lock`, `rust/src/config.rs`, `rust/src/main.rs`, `rust/src/assets.rs`, `www/pet-app.js`, `rust/cat-engine/src/behaviour/app.rs`, `rust/cat-engine/src/behaviour/host.rs`, `rust/cat-engine/src/behaviour/mod.rs`, `rust/cat-engine/src/behaviour/rng.rs`, `rust/cat-engine/src/contract.rs`, `rust/cat-engine/src/lib.rs`, `rust/cat-engine/src/world.rs`, `rust/cat-engine/src/render/mod.rs`, `rust/cat-engine/src/render/dlist.rs`, `rust/cat-engine/src/render/gpu.rs`, `rust/cat-engine/src/render/coat.rs`, `rust/overlay-native/src/engine.rs`, `rust/overlay-native/src/protocol.rs`, `rust/overlay-native/tests/protocol_test.rs`
Creates: `rust/story-model/Cargo.toml`, `rust/story-model/src/lib.rs`, `rust/cat-engine/src/behaviour/story.rs`, `rust/cat-engine/assets/story-parts.json`, `rust/cat-engine/tests/fixtures/story-protocol.jsonl`, `rust/cat-engine/tests/many_cats.rs`, `rust/tests/accept-phase1.sh`
Accept: `bash rust/tests/accept-phase1.sh`
AX: n/a because the script is a test wrapper only

## Goal

Everything the four lanes share, committed before any lane starts: the contract types as stubs, the fixture, the
setting, the ready caps and the "no cat limit" change (user decision 2). After this phase the workspace builds, every
existing test is green, and the only visible change is that more than 8 cats work.

Shared files are touched here first and then by exactly one later phase each (sequenced, never in parallel):
`main.rs` -> phase 6; `behaviour/host.rs`, `behaviour/story.rs` -> phase 3; `render/{mod,dlist,gpu,coat}.rs` -> phase
4; `rust/story-model/src/lib.rs` -> phase 2. `world.rs`, `lib.rs`, `contract.rs`, `behaviour/mod.rs` (`pub mod story;`) and `overlay-native/src/engine.rs` are touched only here. Phase 3 owns `behaviour/` but starts after this phase (Depends-on 1), so the two never hold the directory at once.

## Steps and checks

1. Cat cap removal. `config.rs`: delete `MAX_EXTRA_CATS` (:53) and its `take` calls (:125, :232); `with_extra_cat`
   (:109) always adds; add `pub const CAT_WARN_ABOVE: usize = 20;` (phase 6 pushes it to the panel as
   `catWarnAbove`). `main.rs`: drop the import (:14), the menu enable test (:107, always enabled) and the
   "That's N extra cats already" toast (:608-612). `www/pet-app.js`: delete `MAX_PETS` (:539) and the `.slice` at
   :1269. Engine: `behaviour/app.rs:23` `MAX_PETS` and `behaviour/host.rs:179` `.take(MAX_PETS - 1)` go (no trace
   scenario has more than 2 extras, so traces are unaffected). `many_cats.rs`: a `World` with 25 cats steps 600
   frames without a panic, draws 25 `Item::Cat`, and prints the p95 step time per cat (information for the 20-cat
   warning, not a gate).
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test many_cats`
2. Setting. `Settings.game_mode: String` (`gameMode`: `"sandbox"` default, or `"story"`) with
   `skip_serializing_if = "is_sandbox"`, so a Sandbox user's `settings.json` gains no key; validated in `apply_patch`
   (an unknown value is ignored with a log line). `ExtraCat` is NOT extended: Story cats reach the engine through
   `story::proto` (phase 2), never through `Settings`, so `spec` / `speed` exist only in the protocol (C2).
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat_cursor_pet config::tests::sandbox_settings_roundtrip`
   (new `#[cfg(test)] mod tests` in config.rs: a file written by today's `save_settings` loads and saves to the same
   bytes; a `gameMode: "story"` file keeps the key).
3. Ready caps. `protocol.rs:122` `READY_LINE` becomes `{"t":"ready","caps":["story"]}`; `protocol_test.rs:60` pins
   the new string. `rust/src/main.rs:803-804` reads only `t`, so main stays compatible.
   Check: `cargo test --manifest-path rust/Cargo.toml -p overlay-native --test protocol_test`
4. Engine contract stubs. `contract.rs` gains `Item::Pickup(PickupView)`,
   `PickupView { x, y, r, kind: PickupKind { Cash, Gem }, spin, alpha }` (same float type as the other views).
   `lib.rs` exports `pub fn coat_key_for_spec(spec: &serde_json::Value) -> Result<String, String>`, which calls
   `render::coat::register_spec`, a stub in `coat.rs` returning `Err("not yet")` (phase 4 fills it). The three
   exhaustive `draw_item` matches (`render/mod.rs:51`, `render/dlist.rs:60`, `render/gpu.rs:58`) get an empty
   `Item::Pickup(_) => {}` arm. `rng.rs` gains `pub fn state(&self) -> u32` (restore is `Rng::new(s as u64)`).
   `world.rs` gains `pub story_out: Vec<serde_json::Value>` (reaches the host by step 8) and, where yarn items are pushed (:245-257), one call
   `crate::behaviour::story::frame_items(self, &mut items)` to a stub in the new `behaviour/story.rs` that pushes
   nothing, so the engine lane never edits `world.rs`.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test contract_test`
5. Main-side types in a new library crate, `rust/story-model` (package `story-model`, lib `story_model`; deps only
   `serde` and `serde_json`; added to the `rust/Cargo.toml` workspace `members`, not `default-members`; main gets
   `story-model = { path = "story-model" }`, so no `mod story;`). It has no GUI dependency, so CI tests it without
   the tao/wry/tray-icon libraries the main crate needs (phase 6 step 7). `lib.rs` holds the C3 types, serde derives
   and the public signatures of phase 2 with `unimplemented!("phase 2")` bodies. The RNG is shared source, not a new
   dependency: `#[path = "../../cat-engine/src/behaviour/rng.rs"] mod rng;` inside `lib.rs` (D3).
   Check: `cargo build --manifest-path rust/Cargo.toml -p story-model -p cat_cursor_pet && ! cargo tree --manifest-path rust/Cargo.toml -p story-model | grep -qE 'tao|wry|tray-icon|cat-engine'`
6. Data. `story-parts.json` (the 10 types of C4, the de-duplicated colours with labels, the 7 colour field names),
   made once from `coats.json` with `jq`; the fixture `story-protocol.jsonl` (C2, every message at least once). Phase
   3's `story_engine.rs` and phase 2's `story-model/src/tests.rs` read the fixture, and `story-parts.json` is read by the model with `include_str!`
   (`../../cat-engine/assets/story-parts.json`: a data path, no `cat-engine` dependency).
   Check: `jq -e .types rust/cat-engine/assets/story-parts.json`
7. Panel shim. `assets.rs` `panelAPI` gains `storyAction(op, args)` posting `{t:'story', op, args}` (same pattern as
   `updateConfig`, assets.rs:66). main.rs ignores unknown `t` today, so this is inert until phase 6.
   Check: `grep -n storyAction rust/src/assets.rs`

8. Story events reach the host. The host (`overlay-native/src/host/draw.rs:96`) sees only `StepOut` through
   `Box<dyn Engine>` (`overlay-native/src/engine.rs:11`), never `World`. `contract.rs:232` `StepOut` gains
   `pub story_out: Vec<serde_json::Value>`; `world.rs` `finish_out` (:297) fills it with
   `std::mem::take(&mut self.story_out)`; the `StubEngine` literal (`overlay-native/src/engine.rs:66`) gets
   `story_out: vec![]`. Phase 6 writes each value to stdout.
   Check: `cargo test --manifest-path rust/Cargo.toml -p overlay-native --no-run && cargo test --manifest-path rust/Cargo.toml -p cat-engine --test contract_test`
   (both compile with the new field; `grep -n story_out rust/cat-engine/src/contract.rs rust/overlay-native/src/engine.rs`
   shows both edits).

`accept-phase1.sh` runs: the workspace build (which includes `overlay-native`), `many_cats`, `contract_test`, `behaviour_trace` (Sandbox unchanged),
`protocol_test` and `config::tests`, and exits non-zero on the first failure.

## Rollback

One commit per step; each reverts alone. Step 1 is the only user-visible change (more than 8 cats allowed).
