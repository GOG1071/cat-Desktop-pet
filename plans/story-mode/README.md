# Plan: Story mode game layer (Sandbox + Story), rev 1

Hardness: phases=7 new=4 modules=4 lanes=4
Flags: --auto
PRs: 1

User request (summary of the verbatim intent): rename today's behaviour to "Sandbox mode" and add a "Story mode":
a Reset data button; two starter cats whose type, colour and sex are picked once; cash and gems that fall from the
sky as pickups the user or the cats catch; food, water, sleep and happiness needs per cat that drain over time and
are refilled with bought food and water; auto-sleep at 0 sleep and wake on demand; interactions that trade needs for
happiness; rare breeding (pity 10 % per attempt, certain on the 10th) that makes a kitten looking like the father,
the mother or a mix. Cats keep reacting as today.

User decisions already taken (not re-asked): (1) Linux first: rules once in `rust/src`, on-screen parts in
`rust/cat-engine` + `rust/overlay-native`; JS engine and Android later, separately planned. (2) No cat limit in
either mode, panel warning above 20 cats. (3) Type and colour picked separately; kittens take one parent's type and a
father/mother/blend colour. (4) Starters are one male and one female; kittens random sex; only male + female breed.

Contract: `contract.md` (protocol C2, types C3, coat spec C4, availability C5, save file C6).

## What the code is today (evidence)

- Linux default overlay = `CatCursorPetNative` (`rust/overlay-native`) running `cat_engine::World`; spawned by
  `Helper::spawn` (`rust/src/overlay.rs:256`), stdout read at `overlay.rs:267-273`, lines arrive as
  `UserEvent::PetIpc` (`rust/src/main.rs:801`, `ready` :804, `yarn` :870).
- Protocol: main -> helper `f`/`c`/`a`/`r`/`y`/`v`/`q` lines (`rust/overlay-native/src/protocol.rs:18-30`); `c` and
  `a` carry free JSON (`config_payload`/`action_payload`, `rust/src/overlay.rs:21-31`), so Story needs no new `Cmd`.
  Helper -> main: JSON lines `{"t":"ready"|"log"|"yarn"}`; `READY_LINE` is a const (`protocol.rs:122`) and main reads
  only `t` (`main.rs:803-804`).
- Settings: `settings.json` in `resolve_data_dir` (`rust/src/config.rs:253-297`); `save_settings` writes in place
  and drops errors (`config.rs:326-334`), `load_settings` falls back to defaults silently (`:313-324`).
- Cat caps exist three times: `MAX_EXTRA_CATS = 7` (`config.rs:53`, used :109, :125, :232, main.rs:107, :611),
  engine `MAX_PETS = 8` (`rust/cat-engine/src/behaviour/app.rs:23`, `host.rs:179`), JS `MAX_PETS = 8`
  (`www/pet-app.js:539`, :1269). No behaviour trace has more than 2 extra cats.
- Seeded RNG: mulberry32 `Rng(u32)` (`rust/cat-engine/src/behaviour/rng.rs:4-21`), self-contained; `rust/src` has no
  RNG and does not depend on `cat-engine` (`rust/Cargo.toml:21-32`).
- Clickable object: yarn. The engine emits `{"t":"yarn",balls}` (`behaviour/host.rs:74-86`, gated on
  `yarn_enabled` at :56); main clears the circles when yarn is off (`main.rs:882`, :577) and otherwise sends the
  Wayland input shape (`y` line) and desktop hitboxes (`main.rs:870-900`). On Linux native the helper window gets the
  press itself and forwards `d:btn,x,y,2` (`overlay-native/src/protocol.rs:104`); the evdev hook also sees the press and
  withholds it when `is_on_yarn` (fed by `set_yarn_hitboxes`) says so (`input_hook.rs:709-716`; Windows/macOS
  `:112,132,369,389`). `fast_down` (`host.rs:501-545`) picks yarn only when
  `yarn_enabled` (:512, :519), else falls through to a cat press. Tested by
  `rust/overlay-native/tests/fixtures/yarn-click.sh` under headless Sway (`rust/overlay-native/tests/accept-host.sh:35-36`,
  local only).
- Toast: one slot, `show_toast` (`host.rs:32-36`), action `toast` (`host.rs:339-341`), drawn by `draw_toast`
  (`rust/cat-engine/src/render/toast.rs:180`).
- Coats: 22 in `rust/cat-engine/assets/coats.json`, parsed by `Coat::from_json` (`render/coat.rs:100`), looked up by
  name with `coat()` (`render/coat.rs:165-186`); only names travel on the protocol (`host.rs:175`, :220).
  Patterns: kitsune, mochi, calico, ragdoll, shorthair, galaxy, tuxedo, and none for 8 coats.
- Social acts: `Kind` Greet/Play/Chase/Pounce/Steal/Nap (`behaviour/social.rs:18-26`), all start in `add_act`
  (:166). No per-cat speed multiplier exists (`types.rs` speed fields are per movement only).
- Per-cat config: `ExtraCat {coat, mode, scale}` (`config.rs:59-105`); extras are Roam or Sleep (`host.rs:182`), the
  main cat also Follow (`host.rs:262`); `sync_extra_pets` drops entries with an unknown coat (`host.rs:172-178`).
- Panel: `electron/panel.html`, state in via `push_panel_state` (`main.rs:203-215`), out via the `panelAPI` shim
  (`rust/src/assets.rs:50-66`) to the PanelIpc handler (`main.rs:907`). The panel has no platform check today.
- Tests: `behaviour_trace.rs` replays JS-recorded traces (6 scenarios x 20 seeds); CI `linux-tests.yml` runs engine
  and overlay-native cargo tests; `rust/src` has `#[cfg(test)]` only in `hypr_bind.rs` and `updater/`.
- Android builds its own workspace over `cat-engine` (`android/native/Cargo.toml:16`) and does not use `rust/src`.

## Design

- **Rules in main, drawing in the engine (D2).** `rust/story-model/src/` is a pure model: `step(dt)`, `on_event`,
  `buy_and_feed`, `onboard`, `wake`, `resume(now)`, plus the protocol codec; it returns `StoryOut` actions. Glue
  (`story_wire.rs`) owns the clock, the save cadence and the IPC. The engine shows pickups, runs the catching cat,
  draws custom coats and reports `pickup` and `act` events. The rules then exist once for every desktop platform,
  ready for the later JS/Android step.
- **Cats are the existing cats.** Story cats go out as the ordinary main cat + `extraCats` with an inline coat spec,
  so follow/roam/sleep, social acts, yarn play and reactions work unchanged ("cats still react to actions like
  normal"). Forced sleep = mode `sleep` in the pushed config; wake = back to the user's mode.
- **Sandbox is untouched.** Every engine addition is behind `"story": true`; a Sandbox user's `settings.json` gains
  no key (`gameMode` is omitted while it is `sandbox`), and `behaviour_trace` proves the Sandbox behaviour (D5). The
  one intended Sandbox change is the removed cat cap.
- **Availability by capability, not by OS.** Story is offered only when the overlay's latest ready line says
  `caps:["story"]` (C5). Windows, macOS, the WebKit/GTK3 fallbacks and X11 show Story disabled with a reason;
  nothing half-works. The later JS/Android port only has to draw pickups, report events and add the cap.

## Balance (the design record; phase 2 copies each number once into `rust/story-model/src/balance.rs`)

All needs are 0-100. Times are wall-clock while the app runs unless stated.

| Need | Awake | Asleep | Notes |
|---|---|---|---|
| Food | -8 /h | -3 /h | full -> empty in 12.5 h awake |
| Water | -12 /h | -4 /h | full -> empty in 8.3 h awake |
| Sleep | -10 /h | +25 /h | 0 -> auto-sleep; 100 -> auto-wake (back to the user's mode); full rest in 4 h |
| Happiness | drifts toward target T at 8 /h | same | T = 0.35 food + 0.35 water + 0.30 sleep |

- Starving or thirsty (food or water at 0): T = 0, drift 25 /h ("drops hard"), speed multiplier 0.6, no breeding. No
  death, no illness.
- User wake: any time from the panel. If sleep is below 5 at wake, a 5-minute grace stops the auto-sleep firing again
  at once.
- Low-need toast: once when food, water or sleep crosses 20 downward ("Cat 2 is hungry / thirsty / sleepy").
- Interactions (per cat, at most one counted per 60 s): cat-cat social act (greet, play, chase, pounce, steal) costs
  each participant food 1, water 2, sleep 2 and gives happiness +4; napping together costs nothing and gives +3; a
  user drag or click reaction on a cat costs food 0.5, water 1, sleep 1 and gives +3.
- Pickups: next spawn uniform 180-360 s after the last (about 13 per hour); cash 85 % worth 3-10, gem 15 % worth 1-2;
  at most 3 live; each lies 10 s after landing, then fades 1 s and expires. A pickup with no outcome after 60 s is
  dropped uncredited (engine crash guard).
- Cat catch: at spawn, awake cats roll in index order with `p = 0.05 + 0.30 x happiness/100` (5 %-35 %); the first hit
  is sent as `catcher`. Two cats at happiness 60 catch about 41 % of pickups, about 30 cash per hour.
- Shop: Food pack 15 cash = +40 food; Water 8 cash = +40 water; Treat 1 gem = food and water to 100, happiness +15.
  Target the picked cat or all cats (price x cats fed). An awake cat costs about 5.4 cash per hour, so two cats run a
  surplus on cat catches alone; at happiness 60 the upkeep meets cat income at about 13-14 cats (the user's clicks
  are the margin).
- Start: 60 cash, 2 gems; each starter at food, water, sleep 80 and happiness 70.
- Breeding: a check every 600 s of running time. Eligible pair: one male + one female, both adult and awake, food and
  water >= 40, sleep >= 30, happiness >= 60. Event chance per check `p = 0.01 + 0.03 x clamp((avgH - 60)/40, 0, 1)`,
  so 1 %-4 % (always below 5 %); one random eligible pair per check. On an event, success chance
  `min(1, 0.10 x (pity + 1))`: 10 %, 20 % ... 100 % on the 10th attempt. Pity is ONE global counter, saved, reset to
  0 on success (D7). Expected attempts per kitten 3.66, so about 15 h of eligible running time per kitten at
  happiness 100, 24 h at 80 and 61 h at 60.
- Kitten: sex 50/50; type from father or mother 50/50; colour father 40 %, mother 40 %, blend 20 %. Scale 0.55 at
  birth, linear to 1.0 at 24 h of age (wall clock, offline counts); adult (can breed) at 24 h. Starts at food, water,
  sleep 80, happiness 70. Toast "A kitten was born!" on success; failed attempts are silent.
- Offline: on load, the asleep rates are applied for `min(now - saved_at, 8 h)`; no pickups or breeding offline; a
  clock that went backwards counts as 0. Eight hours away costs 24 food and 32 water.
- Saves: on every credited pickup, purchase, birth, onboarding, wake/sleep, every 60 s, on mode switch and on quit.

## Phases

| # | Phase | Lane | AI wall-clock (h) | File |
|---|-------|------|-------------------|------|
| 1 | Contract stubs, `gameMode` setting, ready caps, cat cap removal in Rust + JS + engine, fixture | serial | 2.5 | phase-1-contract-stubs.md |
| 2 | Story model: needs, pickups, shop, interactions, breeding + pity, coat blend, offline, codec, save file | model | 4 | phase-2-story-model.md |
| 3 | Engine behaviour: pickups, user and cat catching, spec coats, speed, `act` events (Sandbox gated off) | engine | 5 | phase-3-engine-behaviour.md |
| 4 | Renderer: coin and gem sprites, spec coat registry | render | 2 | phase-4-engine-render.md |
| 5 | Panel: mode switch, onboarding, needs, shop, wake, reset, hidden Sandbox controls, 20-cat warning | panel | 3 | phase-5-panel-ui.md |
| 6 | Integration: caps gate, tick, save/load, events, clickable pickups, panel ops, tray, CI, docs | serial | 4 | phase-6-integration.md |
| 7 | Play check on the real desktop (human gate) | serial | 0.5 | phase-7-real-session.md |

Total AI wall-clock: 12 h critical path (2.5 + max(4, 5, 2, 3) + 4 + 0.5) with lanes 2-5 in parallel (row sum 21 h);
waits: the phase-7 human gate (~10 minutes of the user's time), CI on the one PR.

Parallel groups: phase 1 alone; then phases 2, 3, 4, 5 together (4 lanes, one owner per file); then 6; then 7.

## Finish ETA

CLI first line (verbatim): `done by 2027-01-01 15:55 UTC+07:00 [parallel; p80-chain; 2 gates x 10m; agent+gates only] n=43 basis=agent validated=unvalidated (8 of 10 plans measured; backtest of 10 past plans: took 1.78x longer than this figure, hit 2/10)`.
Schedules: sequential 2h23m, parallel 1h30m (recommended), CLI critical path 1 > 2 > 6 > 7. The CLI prices one
generic spawn per phase from history, not phase size, and its own backtest says it runs short; plan against the 12 h
above.

## Dependencies

- Blocked by: nothing; phase 1 starts at once.
- Critical path: 1 -> 3 -> 6 -> 7. Lanes 2, 4, 5 finish inside lane 3's 5 h.
- Blocks: the later, separately planned "Story on the JS engine and Android" step (it reuses `rust/story-model/src/` and
  contract C2; it only has to draw pickups, report events and send `caps:["story"]`).
- Sequenced shared files (never touched by two parallel lanes): phase 1 touches `main.rs`, `behaviour/host.rs`,
  `render/{mod,dlist,gpu,coat}.rs` and `rust/story-model/src/lib.rs` first; afterwards `main.rs` belongs to phase 6 only,
  `behaviour/` to phase 3, `render/` to phase 4, `rust/story-model/src/` to phase 2. `world.rs`, `lib.rs`, `contract.rs`
  are phase 1 only.

## Human steps (do first)

- Phase 7 (`Gate: human`, BLOCKED): OK a ~10-minute run of the app on the live screen with `--story-speed 20`; the
  script restores your settings and story files afterwards. Unblocks phase 7 only.
- The rows of `## Deferred decisions` are taken with defaults; answer one only to pick the other branch.

## Planning waves

Group A: run
Group B: run
Review: 1 reviewer
Fan-out: 4 lanes
Facts: lanes=4 new-rows=4

## Verification topology

| Lane | Verifier | Concurrent? |
|------|----------|-------------|
| model | `bash rust/tests/accept-story-model.sh` (`cargo test -p story-model`) | yes, CPU only |
| engine | `bash rust/cat-engine/tests/story-engine-accept.sh` (`story_engine` + `behaviour_trace`) | yes, CPU only |
| render | `bash rust/cat-engine/tests/story_render_accept.sh` (`story_render` + `render_golden` + `render_extents`) | yes, CPU only |
| panel | `bun tools/story/panel-check.mjs` (stub DOM, fixtures) | yes |

The engine and render lanes build the same crate: each lane works in its own worktree with its own `target/`, so
parallel builds do not lock each other.

Lane sizing: tier=sonnet UNMEASURED; lanes=4; p=0.8; P(all land)=0.4096 (information, not a cap). Lanes are 2-5 h each.

## Contract

Owner: plan author (phase 1 writes the stubs); lanes never edit it, a change request goes to the Owner
File: plans/story-mode/contract.md
Test: rust/overlay-native/tests/protocol_test.rs

## Decision register

| # | Decision | Taken |
|---|---|---|
| D1 | Platforms | Linux native renderer only for the on-screen parts; Story offered only when the latest ready line has `caps:["story"]` (C5); elsewhere disabled with a reason (user decision 1) |
| D2 | Simulation owner | Library crate `rust/story-model` (used by main, no GUI deps so CI can test it): pure, seeded model and protocol codec, no clock reads; engine draws and reports; `story_wire.rs` is the only glue |
| D3 | RNG | mulberry32 shared as SOURCE: `#[path]` include of `cat-engine/src/behaviour/rng.rs` plus a `state()` getter; no new crate, and `rust/story-model` and `rust/src` keep no `cat-engine` dependency (Windows/macOS build size) |
| D4 | Save | `<data_dir>/story.json`, `version: 1`, tmp + `sync_all` + rename; corrupt or newer = error shown, never overwritten; Reset deletes it (a corrupt one is renamed `story.json.corrupt-<ms>`); no Story data in `settings.json`, only the `gameMode` key (C6) |
| D5 | Sandbox safety | Every engine addition behind `config.story`; no new RNG draw when off; `behaviour_trace` green without re-recording; `gameMode` omitted from `settings.json` while `sandbox` |
| D6 | Coat spec | type = base coat key for everything but 7 palette fields; colour = those 7 fields inline; engine merges JSON and reuses `Coat::from_json`; registry key `spec:<fnv16>` (C4). `coat_key_for_spec` lives in `lib.rs` (data, not drawing) so behaviour never calls render code directly |
| D7 | Pity scope | One global counter, saved; reset on success (simplest; with two starters it equals per pair) |
| D8 | Cat identity | engine pet index == story cat index; in Story the engine never drops an entry; cats are only appended (kittens) or all removed (reset) |
| D9 | Panel test | `tools/story/panel-check.mjs` with `node:vm` and a stub DOM; no new npm dependency |
| D10 | Visual checks | Pickup sprites and recoloured coats are judged by eye in phase 7, not pinned by goldens (lean tests) |
| D11 | Need display | Needs shown only in the panel (bars for the picked cat) plus a toast when a need crosses 20; no on-screen bars (keeps the engine light) |
| D12 | Delivery | Lanes push branches and report; the root merges into `feat/story-mode` and opens the one PR (base `staging` if the remote has it, else the default branch) |

Straggler: integrate lanes that landed by about 2x the median lane time; re-spawn a late lane on its remaining diff;
never wait on it.

## Tree

Merge-up tree (trigger printed `"tree":true`, 7 leaves / 47 files (re-run after the story-model crate change); preflight ok; `tree-check` PASS on all five
nodes): `tree/0-root.md` does phases 1, 6 and 7 and the PR; leaves `tree/1-model.md` (phase 2), `tree/2-engine.md`
(3), `tree/3-render.md` (4), `tree/4-panel.md` (5). Each leaf is routed with two `allowed_files` entries (a folder
glob and its test glob).

## Reuse Ledger

| # | Capability | Verdict | Evidence |
|---|---|---|---|
| 1 | Data folder for the save file | REUSE | `resolve_data_dir` @ rust/src/config.rs:253-297 |
| 2 | Atomic, versioned story save with error on corrupt | NEW | `save_settings` @ rust/src/config.rs:326-334 is in-place and drops errors, so it is not reused as is<br>reuse-search: unverified-project-not-indexed<br>scope: rust/ www/ electron/ android/native/ + studio-knowledge \| swept: 2027-01-01 |
| 3 | Seeded RNG | EXTEND | `Rng` @ rust/cat-engine/src/behaviour/rng.rs:4-21 (shared by `#[path]`, add `state()`) |
| 4 | Clickable on-screen object | EXTEND | yarn path: `sync_yarn_hitbox` @ rust/cat-engine/src/behaviour/host.rs:56-86, input shape `y` line @ rust/src/overlay.rs:109-114 from main.rs:870-900, `pointer_msg` @ rust/overlay-native/src/protocol.rs:104, `fast_down` @ host.rs:501-545 |
| 5 | Toast | REUSE | `show_toast` @ rust/cat-engine/src/behaviour/host.rs:32-36, action `toast` :339-341, `draw_toast` @ rust/cat-engine/src/render/toast.rs:180 |
| 6 | Coat table | EXTEND | `coat()` / `table()` @ rust/cat-engine/src/render/coat.rs:165-186, `Coat::from_json` @ coat.rs:100, `assets/coats.json` |
| 7 | Protocol envelopes | REUSE | `Cmd::Config` / `Cmd::Action` @ rust/overlay-native/src/protocol.rs:18-30, `config_payload` / `action_payload` @ rust/src/overlay.rs:21-31 |
| 8 | Panel state and ops bridge | EXTEND | `push_panel_state` @ rust/src/main.rs:203-215, `panelAPI` @ rust/src/assets.rs:50-66, PanelIpc @ main.rs:907 |
| 9 | Social act hook for interaction events | EXTEND | `add_act` @ rust/cat-engine/src/behaviour/social.rs:166 |
| 10 | Per-cat config (mode, scale) | EXTEND | `ExtraCat` @ rust/src/config.rs:59-105, `sync_extra_pets` @ rust/cat-engine/src/behaviour/host.rs:170-200 |
| 11 | Cat moves to a target | EXTEND | `Fetch` @ rust/cat-engine/src/behaviour/types.rs:88 and `start_fetch`/`step_fetch` @ roam.rs:70-90 chase the pet's own yarn; add an optional target point |
| 12 | Headless click test | EXTEND | rust/overlay-native/tests/fixtures/yarn-click.sh, tools/sway-headless/ |
| 13 | Story rules (needs, currencies, shop, breeding, pity, kittens) | NEW | no economy or breeding code: `grep -rniE 'hunger\|thirst\|happiness\|pity\|gacha\|breed\|offspring\|inherit'` over the repo (target/, .git/ excluded) found none outside unrelated text<br>reuse-search: unverified-project-not-indexed<br>scope: rust/ www/ electron/ android/native/ + studio-knowledge (7 queries) \| swept: 2027-01-01 |
| 14 | Pickup sprites (coin, gem) | NEW | drawn with the existing primitives of rust/cat-engine/src/render/canvas.rs; no sprite asset in the repo<br>reuse-search: unverified-project-not-indexed<br>scope: rust/cat-engine/ www/ \| swept: 2027-01-01 |
| 15 | Panel script check | NEW | no panel test in the repo (`ls tools/`: golden, real-session, sway-headless)<br>reuse-search: unverified-project-not-indexed<br>scope: tools/ electron/ rust/ \| swept: 2027-01-01 |

reuse-verdict: REUSE — resolve_data_dir — scope: rust/src/config.rs
reuse-verdict: NEW — story save writer — scope: rust/, www/, electron/, android/native/, studio-knowledge
reuse-verdict: EXTEND — Rng (mulberry32) — scope: rust/cat-engine/src/behaviour, rust/src
reuse-verdict: EXTEND — yarn hitbox, input shape and fast_down path — scope: rust/cat-engine/src/behaviour/host.rs, rust/src/main.rs, rust/src/overlay.rs, rust/overlay-native/src/protocol.rs
reuse-verdict: REUSE — show_toast / draw_toast — scope: rust/cat-engine/src
reuse-verdict: EXTEND — coat table / Coat::from_json — scope: rust/cat-engine/src/render/coat.rs, assets/coats.json
reuse-verdict: REUSE — Cmd::Config / Cmd::Action envelopes — scope: rust/overlay-native/src/protocol.rs, rust/src/overlay.rs
reuse-verdict: EXTEND — push_panel_state / panelAPI — scope: rust/src/main.rs, rust/src/assets.rs, electron/panel.html
reuse-verdict: EXTEND — add_act — scope: rust/cat-engine/src/behaviour/social.rs
reuse-verdict: EXTEND — ExtraCat / sync_extra_pets — scope: rust/src/config.rs, rust/cat-engine/src/behaviour/host.rs
reuse-verdict: EXTEND — Fetch movement — scope: rust/cat-engine/src/behaviour
reuse-verdict: EXTEND — yarn-click.sh + sway-headless — scope: rust/overlay-native/tests, tools/
reuse-verdict: NEW — story rules model — scope: whole repo, studio-knowledge
reuse-verdict: NEW — pickup sprites — scope: rust/cat-engine, www/
reuse-verdict: NEW — panel-check.mjs — scope: tools/, electron/, rust/

Search record, all NEW rows: studio-knowledge `search_knowledge` (7 queries: pet needs drain, pity timer, breeding
inheritance, falling collectible currency, versioned save atomic write, offline catch-up cap, seeded RNG) and
`lookup_project(cat-Desktop-pet)` (no entry), plus a repo grep. The knowledge-retrieval corpus (`doc_search`) was not
connected in this session, so the NEW rows are unverified against it, not greenfield.

## Risk Assessment

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| A Story change leaks into Sandbox and breaks today's behaviour | M | H | D5: all engine code behind `config.story`, no new RNG draw when off (`apply_mode_to` named as the trap); `behaviour_trace` (120 runs) in phase 3 Accept and CI; Sandbox settings round-trip test in phase 1 |
| Story save lost or clobbered (crash mid-write, corrupt file, newer version) | M | H | D4: tmp + `sync_all` + rename; corrupt/newer = error, never overwritten; reset renames a corrupt file; `save_roundtrip_corrupt_reset` test |
| Story half-works on a platform without the on-screen parts | M | H | D1/C5: offered only with `caps:["story"]`, caps replaced on every ready; `gate_needs_caps` test; a fallback restart turns it off for the session |
| Pickup clicks do nothing with yarn off, or also poke the main cat | H (if missed) | M | Phase 3 hit-tests pickups first in `fast_down` regardless of `yarn_enabled`; phase 6 keeps pickup circles through the two yarn-off clears (main.rs:577, :882); `pickup-click.sh` runs with yarn off |
| Story cats shift index when an entry is dropped | L | M | D8: in Story the engine never drops an entry; `story_keeps_indexes_and_speed` test |
| Removing the caps exposes engine code that assumed <= 8 cats | M | M | `many_cats` test (25 cats, 600 frames) in phase 1; 20-cat warning in the panel |
| Many cats cost CPU (each cat's distance field) | H | M | Warning above 20 cats (user decision 2); `many_cats` prints the per-cat step time; no hard cap by design |
| Type + colour mixes look wrong (pattern accents clash with a new fur) | M | M | Accents stay with the type (C4); phase 7 looks at the combos by eye; the palette field list is one data line to change |
| Cat catch never lands (catcher stuck, engine crash, helper restart) | M | L | The model drops a pickup with no outcome after 60 s and on `on_overlay_restart`; a catcher gives up when asleep or grabbed |
| Balance feels off (too grindy, too generous) | H | L | Every number only in `balance.rs`; `--story-speed` test run; tuning is a one-file change |
| A config push other than `ready` (panel change, monitor move) overwrites Story cats with Sandbox cats | H (if missed) | H | Phase 6 step 2: one `push_overlay_config` for all three `eval_config` call sites; `panel_ops` pushes a patch in Story and checks the cats |
| Interaction happiness is rare for extra cats (engine reacts to user clicks and drags only on cat 0 in Follow; extras only through yarn) | H | L | Phase 3 step 5 names the hooks; PACK says so; `user_drag_and_poke_emit` test |
| Story toasts (hungry, kitten, refusals) share the one toast slot and replace each other | M | L | Accepted: toasts are rare and short; a lost low-need toast is visible in the panel bars (D11) |
| Shared crate builds in two parallel lanes lock `target/` | M | L | One worktree and `target/` per lane |
| `settings.json` still saves non-atomically and resets silently on a parse error | H | M | Out of scope here (parked, not changed); Story does not depend on it |

## Self-improvement loop

- Signal: `behaviour_trace` red after a Story change; a `story.json` error reported by a user; a balance complaint.
- Loop: `linux-tests.yml` runs the story tests on every PR (phase 6).
- Fix: a trace failure means Story code ran in Sandbox: fix the gate, never re-record traces for it.
- Guard: the fixture file is read by both sides, so a one-sided protocol change fails a test.

## Deferred decisions

| # | Question | Options | Choice taken | Why | How to reverse |
|---|----------|---------|--------------|-----|----------------|
| DD1 | Need display on screen? | panel only / small bars above cats | Panel bars + low-need toast (D11) | Keeps the engine light; no new text drawing | Add an `Item::NeedBar` in the render lane (~1 h) |
| DD2 | Pity per pair or global? | per pair / global | Global (D7) | Simplest; same result with two starters | Key the counter by sorted pair ids in `story.json` v2 |
| DD3 | Offline time | full catch-up / capped / none | Asleep rates, capped at 8 h | Cats "sleep while you are away"; no punishment for a weekend away | Change `OFFLINE_CAP_H` and the rates in `balance.rs` |
| DD4 | Cat names | names / "Cat N" labels | "Cat N" / "Kitten N" labels | Not asked for; no text input needed | Add a `name` field and a rename box (v2) |
| DD5 | Removing a cat in Story | allowed / not allowed | Not allowed (reset only) | Keeps indexes stable (D8) and the "no changes after confirm" rule | Add a "Rehome" op that rebuilds indexes |
| DD6 | Failed breeding feedback | toast / silent | Silent; toast only on a kitten | Avoids nagging on a rare event | One `StoryOut::Toast` in the breeding branch |
| DD7 | Mode switch and cat sets | separate / shared | Separate: Sandbox cats in `settings.json`, Story cats in `story.json` | Sandbox stays exactly as today | Merge the lists in `story_wire.rs` |
