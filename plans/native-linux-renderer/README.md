# Plan: native Linux renderer for the cat overlay (no WebKit process), rev 2

Hardness: phases=7 new=4 modules=3 lanes=3
Flags: --auto
PRs: 1

User request (verbatim): "change to native renderer for linux".
Goal: on Linux the default cats are drawn by a Rust process with no WebKitWebProcess, with the same look and
behaviour as today, at a fraction of today's CPU. Windows and macOS behaviour is unchanged (the shared lines that
compile there are listed in phase 5).

Review pack: `docs/review/native-linux-renderer/PACK.md` (documents-first gate; `review-pack.cjs check
native-linux-renderer`). Review history: `REVIEW.md` (rev 1 rejected; rev 2 closes B1-B6, see `## Changes in rev 2`).

## What the code actually is (evidence; this reshapes the request)

The default cats are **not VRM models**. They are a procedural 2D Canvas renderer:

- `www/pet-app.js:26` gets a `2d` context; `www/engine/rig.js:1-13` describes the pipeline: FK + two-bone IK
  (`solve` rig.js:342, `ik` :325), ellipsoid slices (`build` :545), a per-frame distance field over a grid that melts
  all parts into one outline (`skin` :807, buffers :712-720; grid step switches on `px`, :1704-1716), then canvas paths:
  shadow :671, rims :848, stripes :925, designer coat :987, collar :1236, face :1326, bubble :1575, fx :1611.
- Coats are palette + morph data, no textures: `COATS` rig.js:36-284 (22 coats).
- Clips are keyframed functions of `t` (`www/engine/clips.js:26`, :93-128, :624-642); poses in `www/engine/pose.js`.
- No lights, MToon or spring bones on the cat path (only 2D shade colours, rig.js:42).
- Yarn ball and click ripples are canvas drawing in `pet-app.js` (`yarn.draw` :307-376, `drawRipple` :1036-1048);
  depth sort cat vs yarn at :1190-1202.
- VRM is an **optional** pet kind (`www/pet-app.js:76-88`) over user-dropped `.vrm` files (`rust/src/config.rs:296-303`),
  three.js + three-vrm (`vrm-src/entry.js:49-58`), served over `pet://.../vrm/` (`rust/overlay-gtk4/src/overlay.rs:34-56`).
  Zero `.vrm/.vrma/.glb/.gltf` files in the repo.
- Toast is a DOM element with CSS fade/slide/shadow (`www/index.html:28-53`, `pet-app.js:99-105`).
- Sounds are original CC0 MP3s base64-packed in `www/engine/sounds.js:3-18`, played by a WebAudio engine with loops,
  fades, per-coat pitch and master gain (`pet-app.js:401-533`). Packed, not absent: the port decodes these bytes.
- Input: no cat-body hit-test; only the yarn pick `yarnAt` (`pet-app.js:713-732`). Buttons come from the main process
  (`rust/src/main.rs:713-750`, evdev `rust/src/input_hook.rs:570-573`) as `d:`/`u:` lines; the input region is the yarn
  circles (`rust/overlay-gtk4/src/overlay.rs:58-72`).
- The JS clears the whole canvas every frame (`wipe`, `pet-app.js:1029-1033`, called :1133); the dirty boxes it
  collects (:1197-1198) are never used. Damage-only drawing is new design here, not a port.

The CPU complaint, as documented (`README.md:38-60` of the repo): whole app ~85% of one core with 8 cats, size 160%,
3840x2160, 60 fps cap, renderer OpenGL, sound off, Hyprland on an RTX 4070 SUPER. Where that CPU goes (UI process,
WebKitWebProcess, GPU process) is not recorded; phase 1 attributes it per process before anything is built.

### Logic inventory: where it lives today

| Concern | Location | Kind |
|---|---|---|
| Frame loop, fps cap | `pet-app.js:1113-1118` | host glue |
| Surface size, resize, spawn | `onResize` :1206-1222, `centerOnSpawn`/`spawnSpot`/`nearMain`/`placePet` :1224-1263 | behaviour |
| DPR, monitor mapping | `pet-app.js:13-19`, `toLocal` :1004-1010, `b:` :1600-1609 | host/behaviour |
| Cat drawing, FK/IK | `rig.js:300-1732` | render |
| Yarn and ripple drawing | `pet-app.js:307-376`, :1036-1048 | render |
| Depth sort and dirty boxes | `pet-app.js:1190-1202`, `catBox` :1024-1027 | behaviour |
| Coat data | `rig.js:36-284` | data |
| State machine | `controller.js:229-230`, tuning :57-76, sit :636, lieDown :532, sit weights :245-247 | behaviour |
| Clips | `clips.js` | behaviour |
| Roaming (yarn 32% when enabled, nap 12%, visit 8%, groom/stretch/purr 6%, stroll 42%) | `pet-app.js:957-1000` | behaviour |
| Follow, drag, reactions, `v:` meow-all | `pet-app.js:1012`, :1412, :1506-1598 | behaviour |
| Social | `pet-social.js`, `SOCIAL_CHANCE` :20, `WEIGHTS` :24 | behaviour |
| Yarn physics and pick | `pet-app.js:111-400`, :683, :713-732 | behaviour |
| Sound engine | `pet-app.js:401-533`, `sounds.js` | behaviour (cues) + host (playback) |
| Toast | `index.html:28-53`, `pet-app.js:99-105`, :1350-1362 | render + behaviour |
| Protocol and envelopes | `rust/src/overlay.rs:20-30,196-233`, `rust/overlay-gtk4/src/overlay.rs:28-184`, `pet-app.js:1297-1609` | host |
| Stall watchdog | `rust/overlay-gtk4/src/overlay.rs:186-225` | host |

## Approach options

| Option | What | For | Against |
|---|---|---|---|
| A. Full Rust port + CPU 2D raster | Pure-Rust engine; tiny-skia 0.12.0 into scratch pixmaps per damage rect, blitted into `wl_shm` on a wlr-layer-shell surface (smithay-client-toolkit 0.21.1); rodio 0.23.0 + symphonia for the original MP3s | No JS engine, no GPU/driver dependency; Canvas ops in use map to tiny-skia (two-point conical gradient with start radius included, tiny-skia `src/shaders/radial_gradient.rs:120-128`); damage-only drawing; renders headless to PNG for tests | ~5.3k JS lines to port faithfully; the distance field may still cost too much per cat (per-cat budget measured in phase 2, C4.6); WebAudio semantics re-done |
| B. Embedded JS + native shims | Same JS in `rquickjs` 0.15.0 with Canvas2D, WebAudio and DOM-toast shims | Behaviour stays the JS code | QuickJS is an interpreter: the distance-field loops run slower than in JSC's JIT, so CPU can go UP; three shims |
| C. GPU raster (wgpu 31.0.1 + vello/femtovg) | Same as A, GPU raster | Moves raster off the CPU | NVIDIA driver variance; transparent-surface alpha on Vulkan+Wayland unconfirmed; only worth it if phase 2 shows the CPU path cannot meet budget |
| D. Keep WebKit, tune it | Use the dirty boxes, smaller canvas | Smallest change | A WebKit process stays (fails the goal) |

A native VRM path has no ready Rust crate outside Bevy (`bevy_vrm` 0.5.0, `bevy_vrm1` 0.11.1 need bevy 0.20; `gltf`
1.4.1 reads VRM extensions only as raw JSON; crates.io API, retrieved 2026-12-31).

**Recommendation: A**, with the cost decision moved early: phase 2 and 3 fail their Accept when the per-cat budget
(C4.6) is missed, so a switch to option C or an algorithm change is decided after phase 2, not after integration.

## Phases

| # | Phase | Lane | AI wall-clock (h) | File |
|---|-------|------|-------------------|------|
| 1 | Contract rev 2, stubs, profile, JS references, toast and extents capture, harnesses, per-process baseline | serial | 6 | phase-1-contract-baseline.md |
| 2 | Render port: cat, yarn, ripple, toast; extents test; per-cat draw budget | render | 10 | phase-2-render-port.md |
| 3 | Behaviour port (f64): controller, clips, World, resize/spawn, social, audio frames; per-cat step budget | behaviour | 9 | phase-3-behaviour-port.md |
| 4 | Native Wayland host: layer-shell, format-converting blit, buffer-age damage, watchdog, protocol, audio | host | 6 | phase-4-wayland-host.md |
| 5 | Integration: picker, fallback, packaging, PR CI workflow, real-World blit test, docs | serial | 4 | phase-5-integration.md |
| 6 | Headless measurement: CPU at the README scenario, frozen-clock visual, multi-monitor, fallback | serial | 2 | phase-6-measure.md |
| 7 | Real-session A/B on this Hyprland + NVIDIA machine (human gate) | serial | 1 | phase-7-real-session.md |

Total AI wall-clock: 23 h critical path (6 + max(10, 9, 6) + 4 + 2 + 1) with lanes 2-4 in parallel (row sum 38 h);
waits: the phase-7 human gate (the user's OK for a 5-minute run on the live screen), ~1-2 h of headless runs, one
review round of the pack, CI. Rev 1 was 17 h; the 6 h added are the contract gaps (B2), the early budgets and real-session
run (B3), the check redesign (B5) and the blit/damage work (B6).

Merge-up tree (trigger printed `"tree":true`, preflight ok): `tree/0-root.md` (phases 1, 5, 6, 7), leaves
`tree/1-render.md` (2), `tree/2-behaviour.md` (3), `tree/3-host.md` (4). Leaf budgets raised (N4): 140, 140, 100 turns;
each leaf writes milestones to `progress/<id>.md`.

## Finish ETA

CLI first line (verbatim): `done by 2026-12-31 17:25 UTC+07:00 [parallel; p80-chain; 2 gates x 10m; agent+gates only] n=43 basis=agent validated=unvalidated (8 of 10 plans measured; backtest of 10 past plans: took 1.78x longer than this figure, hit 2/10)`.
Schedules: sequential 2h23m, parallel 1h48m (recommended), critical path 1 > 2 > 5 > 6 > 7. The CLI prices one generic
spawn per phase from history, not phase size, and its own backtest says it runs short; plan against the 23 h above.

## Dependencies

- Blocked by: the review pack approval (B1) before phase 1 starts building; nothing else.
- Critical path: 1 → 2 → 5 → 6 → 7. Lanes 2, 3, 4 run in parallel after 1; 3 and 4 are off the critical path.
- The host leaf consumes `render::draw_item` and `World` (D9); it links the phase-1 stubs until they merge.

## Human steps (do first)

- Phase 7 (`Gate: human`, BLOCKED): OK a ~5-minute run of the app with 8 cats on the live Hyprland screen (the script
  refuses while `gpu-screen-recorder` runs and restores your settings). Unblocks phase 7 only.
- D-U1..D-U3 in `## Deferred decisions` are taken with defaults; answer them only to pick the other branch.

## Planning waves

Group A: run
Group B: run
Review: 1 reviewer
Fan-out: 3 lanes
Facts: lanes=3 new-rows=4

## Verification topology

| Lane | Verifier | Concurrent? |
|------|----------|-------------|
| render | `bash rust/cat-engine/tests/accept-render.sh` (goldens at px 1/2/3.2, yarn, ripple, toast, extents, draw budget) | yes, CPU only (bench pinned to one core) |
| behaviour | `bash rust/cat-engine/tests/accept-behaviour.sh` (120 seeded traces, audio frames, clips, step budget) | yes, CPU only |
| host | `bash rust/overlay-native/tests/accept-host.sh` (protocol, compose/damage, audio, headless Sway smoke) | yes, private XDG_RUNTIME_DIR |

Benchmarks in two lanes share one machine: each bench runs with `taskset` on its own core and reports p50/p95, so a
parallel lane does not make the other miss its budget.

Lane sizing: tier=sonnet UNMEASURED; lanes=3; p=0.8; P(all land)=0.512 (information, not a cap)

## Contract

Owner: plan author (phase 1); lanes never edit it, a change request goes to the Owner
File: plans/native-linux-renderer/contract.md
Test: rust/cat-engine/tests/contract_test.rs

## Decision register

| # | Decision | Taken |
|---|---|---|
| D1 | Engine crate | `rust/cat-engine` (lib, no Wayland/GTK deps); phase 1 owns `lib.rs` + `contract.rs` and writes stub signatures; render owns `src/render/`, behaviour owns `src/behaviour/` + `src/world.rs`; f64 outside `render/` |
| D2 | Host process | `rust/overlay-native`, binary `CatCursorPetNative`, same stdin/stdout protocol and envelopes as `overlay-gtk4` (C1); no asset serving; no GTK or WebKit linkage; empty `main` and no deps on non-Linux |
| D3 | Raster and present | tiny-skia into a scratch pixmap per merged damage rect, blitted into the shm buffer with format conversion (`Abgr8888` plain copy, else `Argb8888` R/B swap); per-buffer accumulated damage; pool 2, grows to 3; no wgpu |
| D4 | Fidelity oracle | Goldens, traces and extents from the CURRENT JS in phase 1; toast golden from the real WebKit page; tolerances C4 |
| D5 | Assets | Coats, sounds and loop points dumped from the JS sources; dumps self-hashed (hand edit = red) |
| D6 | Fallback | Native fails (spawn error, exit before `ready`, crash) → WebKit GTK4 helper for the session, then GTK3; reason and exit code logged |
| D7 | Delivery | Lanes push branches and report; root merges and opens the one PR (base `staging` if the remote has it, else default) |
| D8 | Dependencies and build | Phase 1 declares every planned crate, proves each with `dep_smoke`, commits `Cargo.lock`; `overlay-native` in `default-members`; `opt-level = 3` overrides for cat-engine, overlay-native, tiny-skia, tiny-skia-path (`[profile.release]` stays `z` for the existing app) |
| D9 | Who draws | `World::step` returns a sorted `Frame`; the host composes it with `render::draw_item`; behaviour never calls render |
| D10 | Two implementations | The JS stays for Windows, macOS, VRM and the Linux fallback (coordinator decision, 2026-12-31). www/ drift is surfaced by a non-blocking CI warning; whoever changes www/ behaviour ports it or files an issue |

Straggler: integrate lanes that landed by about 2x the median lane time; re-spawn a late lane on its remaining diff;
never wait on it. A lane that misses its C4.6 budget reports instead of finishing; the root decides (optimise, or
option C) before phase 5.

## Reuse Ledger

| # | Capability | Verdict | Evidence |
|---|---|---|---|
| 1 | Helper process protocol and envelopes | REUSE | `Helper` @ rust/src/overlay.rs:20-30,196-233; helper side rust/overlay-gtk4/src/overlay.rs:28-184 |
| 2 | Renderer picker | EXTEND | `RENDERERS` @ rust/src/config.rs:42-49; pills electron/panel.html:285-289; toast label rust/src/main.rs:789 |
| 3 | Overlay restart and fallback | EXTEND | `restart_overlay!` @ rust/src/main.rs:515-531, `overlayExit` @ :802-815 |
| 4 | Cat, yarn, ripple, toast drawing; behaviour; sound semantics | REPLACE | www/engine/rig.js, clips.js, controller.js, pose.js, www/pet-app.js, www/pet-social.js: ported for the Linux default path only; the JS stays for Windows, macOS, VRM and fallback (D10) |
| 5 | Layer-surface setup, yarn input region, stall watchdog | REUSE | rust/overlay-gtk4/src/overlay.rs:58-102,186-225 (same parameters, thresholds adapted to frame callbacks) |
| 6 | Rust 2D raster | NEW | tiny-skia 0.12.0<br>reuse-search: unverified-project-not-indexed<br>scope: rust/ www/ \| swept: 2026-12-31 |
| 7 | Layer-shell client | NEW | smithay-client-toolkit 0.21.1<br>reuse-search: unverified-project-not-indexed<br>scope: rust/ \| swept: 2026-12-31 |
| 8 | Native audio | NEW | rodio 0.23.0 + symphonia<br>reuse-search: unverified-project-not-indexed<br>scope: rust/ www/ \| swept: 2026-12-31 |
| 9 | JS golden/trace harness + headless Sway harness | NEW | none in repo (`rg -n -i` for WLR_BACKENDS, grim, headless: one comment at rust/src/platform_linux.rs:3)<br>reuse-search: unverified-project-not-indexed<br>scope: rust/ www/ vrm-src/ packaging/ \| swept: 2026-12-31 |

reuse-verdict: REUSE — Helper — scope: rust/src/overlay.rs, rust/overlay-gtk4/src
reuse-verdict: EXTEND — RENDERERS — scope: rust/src/config.rs, electron/panel.html, rust/src/main.rs
reuse-verdict: EXTEND — restart_overlay — scope: rust/src/main.rs
reuse-verdict: REPLACE — CatRig/CatController/CatClips/PetSocial/yarn/ripple (Linux path only) — scope: www/
reuse-verdict: REUSE — layer surface + input region + watch_frames — scope: rust/overlay-gtk4/src/overlay.rs
reuse-verdict: NEW — tiny-skia raster — scope: rust/, www/, studio-knowledge
reuse-verdict: NEW — sctk layer-shell host — scope: rust/, studio-knowledge
reuse-verdict: NEW — rodio audio — scope: rust/, studio-knowledge
reuse-verdict: NEW — golden + headless Sway harness — scope: whole repo, studio-knowledge

Search record, all NEW rows: studio-knowledge `search_knowledge` (13 queries: vrm renderer, mtoon shader, spring bone,
layer shell, wgpu overlay, input region, desktop pet, cursor chase, headless sway, grim screenshot, rquickjs, boa engine,
cat cursor pet) + `lookup_project(cat-Desktop-pet)` (no entry) + repo grep. The knowledge-retrieval corpus
(`doc_search`) was NOT reachable in this session, so these rows are unverified against it, not greenfield.

## Risk Assessment

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Native distance field still too slow (JS at ~1.5 ms/cat is JIT-compiled typed arrays; a 4x cut is not guaranteed) | medium | high | Per-cat budget (C4.6) fails phase 2/3 Accept early; opt-level 3 (D8); damage-only; decision point before phase 5: optimise (cache fields while a pose is unchanged) or option C |
| `opt-level = "z"` pessimises the hot loops | high (if missed) | high | D8 per-package `opt-level = 3`; benches run in the release profile, so a missing override shows as a budget miss |
| Port drifts from the JS look | medium | high | Goldens from the real JS at px 1/2/3.2, outline/shadow on and off, yarn, ripple; toast from real WebKit (C4.1-C4.2) |
| Behaviour traces diverge on ulp differences (libm vs JSC) | medium | medium | f64 throughout; 10 s scenarios x 20 seeds; ulp flips reported, at most 2 of 120 (C4.4) |
| R/B swapped or alpha wrong on screen | medium | high | D3 format-converting blit; `compose_test` (bytes), `blit_world_test` (real World), frozen-clock grim check in phase 6 |
| Damage leaves stale pixels (rotating buffers, cat outside its box) | medium | high | Per-buffer accumulated damage + 3-buffer rotation test; `CAT_BOX` measured from JS extents + `render_extents` test |
| JS harness cannot run pet-app.js outside a browser (DOM, WebAudio) | medium | high | Phase 1 builds the DOM/AudioContext stub first and stops if a trace cannot be produced; fallback is engine-level traces plus phase 6 frozen-clock checks |
| Sound loops click or gap | medium | medium | Symphonia gapless, PCM loop source, sample-count test against the LAME header |
| Watchdog fires at low maxFps or after unlock | medium | medium | Timer fallback commit; remap only after 3 fallback timeouts while visible, 30 s cooldown |
| Existing users on renderer `""` switch to native on update | high | medium | Intended (D-U3); fallback chain; `gl`/`vulkan`/`cairo` still pick WebKit |
| Real-session result differs from headless | medium | medium | Phase 7 measures the README scenario on the real machine; "CPU fixed" is claimed only after it |
| Compositor without layer-shell (GNOME), X11 | high | low | Unchanged: `uses_layer_shell()` false keeps the GTK3/wry overlay (rust/src/main.rs:287); exit 10 path unit-tested only |
| Two implementations drift | high | medium | D10: non-blocking CI warning on www/ changes; noted in README |
| Shared checkout with other sessions | medium | medium | Each tree node in its own `git worktree`; new crates only until phase 5 |

## Self-improvement loop

- Signal: a golden, trace or budget test goes red, or the www/ drift warning appears on a PR.
- Loop: `linux-tests.yml` runs on every PR and push (phase 5; release.yml runs only on tags and manual dispatch).
- Fix: regenerate goldens only when the JS changed on purpose (phase 1 scripts); never re-pin to make a red pass.
- Guard: `contract_test` fails on a hand-edited dump; budgets fail benches; the drift check warns both ways.

## Changes in rev 2

| Item | What changed |
|---|---|
| B1 | Review pack `docs/review/native-linux-renderer/` (PACK.md, pack.json), approved by a fresh agent; README links it |
| B2.1 | `Item::Yarn`/`Item::Ripple` + `render::draw_item` (render lane), goldens for yarn and ripple; depth sort in `World` (C2) |
| B2.2 | `HostCmd::Resize{w,h,scale}`; phase 3 ports `onResize`, `centerOnSpawn`, `spawnSpot`, `nearMain`, `placePet` |
| B2.3 | `AudioFrame` (loops on/off with fade-in/out, one-shots, stop, hush, master gain, enabled); `v:` = meow-all (C1, C2) |
| B2.4 | C1 documents `{silent,config}`, `{action,payload}`, toast payload, `extraCats` forms, Settings keys, `d:` flag bits |
| B2.5 | f64 outside `render/`; transition compare by (kind, order, time within one frame); RNG order and always-ready audio |
| B3 | Baseline per process at the README scenario headless + read-only sample of the running app; per-cat budgets in phase 2/3 Accept; absolute target; phase 7 real-session A/B |
| B4 | `opt-level = 3` overrides for the new crates and tiny-skia (D8) |
| B5 | Frozen-clock visual check vs JS golden (phase 6); toast golden from real WebKit + curve test + font test; goldens at px 1/2/3.2 and options on/off; buffer-age damage + extents test; `linux-tests.yml` on PRs; drift is a warning |
| B6 | Scratch pixmap + format-converting blit (D3); byte test in phase 4, real-World test in phase 5 |
| N2-N11 | Watchdog timer fallback; default-members and cfg gating; fixtures owned by phase 4; gapless decode test; tiny-skia gradient verified in source and in `dep_smoke`; leaf budgets; wait for `r` before mapping; fractional scale named as a known gap |

## Deferred decisions

| # | Question | Options | Choice taken | Why | How to reverse |
|---|----------|---------|--------------|-----|----------------|
| D-U1 | Move the control panel off WebKit on Linux too? | overlay only / lazy panel webview / native panel | Overlay only | The overlay is the CPU problem; the panel is idle when hidden (built eagerly, rust/src/main.rs:441-460) | Ask for "lazy panel" (~1 h) or "native panel" (new lane, ~6-8 h) |
| D-U2 | Native path for `petKind: vrm`? | keep WebKit for VRM / native glTF + MToon + spring bones | Keep WebKit for VRM only | Opt-in, no repo assets to test against, Rust VRM crates need Bevy | Follow-up plan; phase 5 already routes by pet kind |
| D-U3 | Default renderer on Linux | native default / opt-in pill | Native becomes the `""` (Default) key, labelled "Native"; `gl`/`vulkan`/`cairo` still select WebKit | Goal is no WebKit by default; no new key, no migration, panel stays 5 pills | Point `""` back at `CatCursorPetOverlay` in `Helper::spawn` selection (phase 5) |
