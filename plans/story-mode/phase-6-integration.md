# Phase 6: Integration in the main process and the native host (serial)

Lane: serial
Depends-on: 2, 3, 4, 5
AI wall-clock: 4 h
Owns: `rust/src/main.rs`, `rust/src/overlay.rs`, `rust/overlay-native/src/host/draw.rs`, `rust/overlay-native/tests/accept-host.sh`, `.github/workflows/linux-tests.yml`, `README.md`
Creates: `rust/src/story_wire.rs`, `rust/overlay-native/tests/fixtures/pickup-click.sh`, `rust/tests/accept-story.sh`, `docs/story-mode.md`
Accept: `bash rust/tests/accept-story.sh`
AX: n/a because the scripts are test wrappers only

## Goal

Wire the model (phase 2), the engine (3, 4) and the panel (5) together in the running app, with the platform gate of
contract C5. After this phase Story mode is playable on Linux with the native renderer and disabled, with a reason,
everywhere else.

## Steps and checks

1. Host drain: `host/draw.rs` writes every value of `StepOut.story_out` (phase 1 step 8) as one stdout line after the yarn message
   (draw.rs:97 pattern).
   Check: `bash rust/overlay-native/tests/fixtures/pickup-click.sh` (end to end: the drained `pickup` line reaches
   main's stdout reader; see step 4).
2. Capability and mode: main stores `caps` from every `ready` line (main.rs:804), replacing the previous value (a
   restart that falls back to the WebKit helper sends `ready` without caps, so Story turns off). Before the first
   `ready` Story is pending: no step, no save. One `push_overlay_config(...)` in `story_wire.rs` builds the config
   (Story fields when `gameMode == "story"` and caps contain `story`, else the Sandbox `Settings` payload plus
   `story.reason`, C5) and calls the overlay. EVERY config push goes through it: `overlay.eval_config` has three
   callers, `apply_patch` (main.rs:594, any panel or tray change), the `ready` handler (:825) and the monitor move
   (:974), and all serialize `Settings` (`overlay.rs:21-28`), so any of them left direct would
   overwrite Story cats with Sandbox cats. After this step `grep -n "eval_config" rust/src/main.rs` finds none.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat_cursor_pet story_wire::tests::gate_needs_caps` (plus
   the `panel_ops` check of step 5 for the override).
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat_cursor_pet story_wire::tests::gate_needs_caps`
3. Tick and persistence (`story_wire.rs`, glue only, no rules): a 1 s tick on the existing event loop timer calls
   `Story::step(1.0)` and acts on each `StoryOut` (push config built with `story::proto`, `a storyItem`,
   `a storyClear`, `a toast`, save). Save on every `StoryOut::Save`, every 60 s, on mode switch and on quit. Load at
   start and on switching to Story; `resume(now)` applies the offline catch-up. A load error sets `story.error` and
   freezes the story (no step, no save) until Reset data. An overlay restart (`restart_overlay`, main.rs:515-531)
   calls `Story::on_overlay_restart()`. A `--story-speed N` flag (test aid for phase 7, parsed next to `--multi`,
   main.rs:341) passes `N` seconds of model time per tick, starts a fresh onboarding at pity 9, and turns off every
   save (settings and story, as `--multi` does), so a test run never touches real progress.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat_cursor_pet story_wire::tests::load_error_freezes`
4. Events in and clickable pickups: `pickup` and `act` lines (handler beside `yarn`, main.rs:870) decode with
   `story::proto` and go to the model. Pickup circles from the `yarn` message are kept in their own list and merged
   into `set_yarn_shape` (the Linux input shape) and `set_yarn_hitboxes` AFTER the yarn-off clear (main.rs:882), and
   the `apply_patch` clear (main.rs:577) keeps them, so pickups stay clickable with yarn off.
   Check: `bash rust/overlay-native/tests/fixtures/pickup-click.sh` (headless Sway like `yarn-click.sh`, yarn
   disabled: spawn one pickup with no catcher, virtual click on it, expect exactly one `"by":"user"` line; a click
   beside it yields none).
5. Panel: `push_panel_state` adds `catWarnAbove` and the `story` object of phase 5; the PanelIpc handler (main.rs:907)
   routes `{t:'story', op}` (`onboard`, `buy`, `wake`, `mode`, `reset`) to the model (`mode` calls `set_user_mode`, phase 2) and pushes state back; a refused op sets
   `notice`. `reset` asks nothing more (the panel did the two-step confirm), calls `save::reset`, clears pickups and
   shows onboarding.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat_cursor_pet story_wire::tests::panel_ops` (each op
   changes the state it names; `mode {cat:1, mode:'sleep'}` shows in the next pushed `extraCats[0].mode`; in Story an
   `updateConfig` for `size` or `fps` still pushes a config whose `extraCats` are the Story cats and whose `story` is
   true, not the settings cats; in Sandbox the same patch pushes the settings cats.)
6. Tray menu (main.rs:101-109): in Story, "Change coat", "Add another cat" and "Remove extra cats" are disabled (the
   Story rules own the cat list); Sandbox unchanged.
   The digit hotkeys that change cat state (`trigger_digit`, main.rs:599) are gated the same way: in Story `6` (next
   coat, writes `settings.coat`) and `7` (next mode, writes `settings.mode`) do nothing (a toast says "Use the panel
   in Story mode"), and `EXTRA_ADD` / `EXTRA_CLEAR` are ignored; digits 1-5, 8, 9 are unchanged.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat_cursor_pet story_wire::tests::tray_items_by_mode`
   (also asserts `settings.coat` and `settings.mode` are unchanged after digits 6 and 7 in Story).
7. CI and docs: `linux-tests.yml` adds `story_engine`, `story_render`, `many_cats` and `cargo test -p
   cat_cursor_pet story::`; `accept-host.sh` adds `pickup-click.sh` (local, headless Sway, like `yarn-click.sh`).
   `docs/story-mode.md` holds the rules for players and the balance table; README gets a short "Sandbox and Story"
   section linking it, with "Story mode: Linux native renderer only for now".
   Check: `bash rust/overlay-native/tests/accept-host.sh`

`accept-story.sh` runs the workspace build, `cargo test -p cat_cursor_pet story::` and `story_wire::`,
`story_engine`, `story_render`, `behaviour_trace`, `protocol_test` and `pickup-click.sh`, and exits non-zero on the
first failure.

## Rollback

Reverting this phase leaves Story unreachable (no wiring) while phases 1-5 stay harmless: the panel shows Story as
unavailable because no `story` state is pushed.
