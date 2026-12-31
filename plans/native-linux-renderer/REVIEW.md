# Review: native Linux renderer plan (design level, read-only)

Reviewer: t1k-code-reviewer (adversarial). Date: 2026-12-31. Scope: `plans/native-linux-renderer/` (README, contract, phases 1-6, tree/) checked against `www/`, `rust/src/`, `rust/overlay-gtk4/`, `.github/workflows/release.yml`, `packaging/linux/`. No source files were edited. Nothing was built or run except `review-pack.cjs check` and `validate-reuse-search.cjs`.

## Verdict: REJECT as written (fixable; expect APPROVE-WITH-CHANGES after the blocking items)

The plan's evidence base is strong: the cat really is a procedural 2D canvas, the original-first discipline is real, and the lane split is mostly sound. Four things stop approval:

- The frozen contract has holes the lanes will hit on day one.
- The CPU target is never measured on the thing the user complained about.
- The visual and trace checks would go red on a correct port or green on a wrong one.
- A build setting silently pessimises the whole approach.

## Tool results

- `bun ~/.claude/scripts/review-pack.cjs check native-linux-renderer --json` returned `{"ok":false,... "file missing: PACK.md","file missing: pack.json"}`. `docs/review/` does not exist. Exit 1.
- `validate-reuse-search.cjs plans/native-linux-renderer/README.md` returned PASS, 9 ledger rows ok. The three NEW rows are honestly marked `unverified-project-not-indexed`, so the clean-miss token is not abused.

## Blocking issues

**B1. No approved review pack (documents-first gate).**
- The global rule `documents-first.md` says new behaviour is built only after a fresh agent, not its author, approves a pack (`review-pack.cjs check`).
- This plan builds a whole new renderer and host. The check above is red: no pack exists, and the README does not mention one.
- Fix: `review-pack.cjs init native-linux-renderer`, fill it, and have a fresh agent approve it. I did not do this; it is the author's and approver's job.

**B2. The frozen contract (C2) is missing things the JS does. Lanes cannot edit it, and editing `Provides` after children spawn is forbidden (`tree/0-root.md`, `forbidden`).** Every item below becomes a stop-and-re-brief mid-flight.

1. **Yarn and ripple drawing have no owner and no API.**
   - `yarn.draw(ctx)` is canvas code in `www/pet-app.js:307-376`. It draws a shadow, an outline, a clipped sphere with 3D-rotated strands, and a tail path.
   - `drawRipple` is at `www/pet-app.js:1036-1048`.
   - The render lane ports "the drawing half of rig.js" plus the toast (`phase-2-render-port.md`). `render/mod.rs` exports only `draw_cat` and `draw_toast` (`contract.md:49-50`).
   - The behaviour lane lists yarn physics and ripples, and `World::draw` calls only `draw_cat`/`draw_toast` (`phase-3-behaviour-port.md`).
   - So yarn and ripple rendering fall to the behaviour lane. That lane has no tiny-skia brief and no golden for them. Goldens cover cats, the toast and a damage case (`contract.md:73-75`).
   - The yarn ball is the second most visible element. Draw order and depth sort (cat vs yarn by `c.y` vs `b.z*SE`, `yarnUnder`, `pet-app.js:1195-1202`) also live only in `World`.
   - Fix: add `draw_yarn` and `draw_ripple` to the contract and the render lane. Add goldens for ball poses, tail and `showOutline`/`showShadow` on and off.

2. **`World` has no way to learn the logical surface size.**
   - `HostCmd` is `Fast | Config | Action | Visible` (`contract.md:43`). JS reads `W`/`H` from `window.innerWidth` and handles resize in `onResize` (`pet-app.js:1206-1222`).
   - `onResize` calls `cat.setBounds`, `yarn.bounds` and `centerOnSpawn`. `applyConfig`/`applyModeTo` also depend on `W`/`H`.
   - `b:` carries physical monitor bounds, not the surface size (`pet-app.js:1600-1609`). The toast placement (`bottom: 36px`, centred, `index.html:28-31`) needs it too.
   - The inventory table (`README.md:47-63`) lists `toLocal`, `b:` and DPR but never `onResize`, `centerOnSpawn`, `spawnSpot` or `nearMain` (`pet-app.js:1224-1250`). Phase 3 mentions spawn nowhere.
   - Fix: add `HostCmd::Resize{w,h,scale}` and list `onResize`, `centerOnSpawn`, `spawnSpot` and `placePet` in phase 3.

3. **`SoundCue` cannot express the WebAudio behaviour.**
   - The JS has stateful loops. `loop(n, want)` is evaluated every frame from the set of cat states (`pet-app.js:464-486, :523-532`).
   - Fade-in is a `linearRampToValueAtTime` of `fade` seconds. Fade-out is a `setTargetAtTime` exponential with time constant `out/3`, then `stop(t + 2*out)` (`:464-492`).
   - `hush()` fades 0.05 s. `fall` is a one-shot stopped on a state change (`:488-496`, `:511-521`).
   - Master gain `out.gain = cfg.soundVolume` is set every frame (`:518`). `cfg.sound=false` hushes everything.
   - The contract has one `ramp_ms`, `stop_groups` and no master volume or enable flag (`contract.md:44-47`).
   - Phase 4 also misreads the protocol: "volume from `v:` and config" (`phase-4-wayland-host.md`). `v:<loud>` is a meow trigger for every cat (`pet-app.js:1593-1598`, `contract.md:16`), not a volume level.
   - Fix: model loop on/off levels with separate fade-in and fade-out shapes, `rate`, `loop_start`/`loop_len`, one-shot `vary`, and add `master_gain` and `sound_enabled` to `StepOut`.

4. **Config and action envelopes are mis-specified.**
   - The contract says `c <json>` is "keys as `applyConfig`" and `a <json>` lists action names (`contract.md:17-18`). The actual wire format is `{"silent":bool,"config":{...all Settings..., "toast":..}}` (`rust/src/overlay.rs:20-26`) and `{"action":..,"payload":..}` (`overlay.rs:28-30`).
   - The helper side calls `__petConfig(JSON.parse(s))` on the whole envelope (`rust/overlay-gtk4/src/overlay.rs:146`).
   - The `silent` flag and the in-config `toast` key suppress or trigger the toast (`pet-app.js:1350-1362`). The `toast` action payload is `{text}`. None of this is in the contract.
   - Fix: copy the envelope shapes and the full key list (`extraCats` as `{coat,mode,scale}` or a bare string, per `config.rs:226`).

5. **f32 in the behaviour contract.**
   - `World::step(dt: f32, ...)` and `Rect` are f32 (`contract.md:39,53`). The traces demand an identical state-transition list and positions within 0.5 px over 60 s (`contract.md:77-78`).
   - That path is a seeded chain of thresholds, random draws (`Math.random` sites: `pet-app.js` 29, `pet-social.js` 10, `controller.js` 2) and feedback physics, run on f64 in JS.
   - One frame of f32 drift flips a threshold and shifts a roam decision. After that, every later random draw lands on a different decision, so the whole trace diverges.
   - Fix: f64 throughout `behaviour/` and `world.rs` (f32 only in raster). Compare transitions as (kind, order, time within 1 frame), not bit-exact. State the RNG-call-order policy for the sound `Math.random` calls (`pet-app.js:459`, `:499-500`).
   - The sound `Math.random` calls are gated on `ready(n)`, which depends on async `decodeAudioData`. The harness's `AudioContext` stub must define "ready" (suggest always ready), or the RNG stream differs between JS and Rust.

**B3. The CPU target does not measure the user's problem, and no cost model exists.**
- The 85% figure in `README.md:42-62` is: 8 cats, 3840x2160 at 160 Hz, size 160%, 60 fps cap, renderer OpenGL, real Hyprland with NVIDIA.
- The phase-1 baseline matrix is "maxFps 30 and 60, 1 and 4 cats, roam" on headless Sway with `WLR_RENDERER=pixman` (`phase-1-contract-baseline.md:24-27`). The output size is unspecified. A headless Sway default is small, but cost scales with pixels.
- Phase 6 states plainly that the real session is "Not measured here" (`phase-6-measure.md`). So the ratio `native <= 25% of WebKit` is a ratio inside an environment where WebKit takes a software path.
- It does not show that the user's 80% drops. It does not attribute the baseline either: UI process, WebKitWebProcess and GPU process are lumped together. The plan itself says "Likely CPU cause (to measure in phase 1, not assumed)" (`README.md:41`), but phase 1 only records totals.
- Per-frame cost per cat is never budgeted. The README scenario uses a high-quality path (`px > 3` gives grid step 0.55, `rig.js:716`, `rig.js:1704-1706`). With about 9 distance fields over a 400x400 CSS-px grid, the grid is roughly 500k cells per cat.
- At 8 cats and 60 fps, JS already spends about 14 ms per frame total, so about 1.5 ms per cat. JSC's JIT on typed arrays is within a small factor of native. A 4x reduction (the 25% target) is not obviously reachable by moving the same algorithm to Rust.
- Phase 2's Accept is pixel-diff only, with no timing. The first CPU number arrives in phase 6, after integration. The only escape then is "option C GPU", a re-plan.
- Fix:
  1. Add a per-cat `step`+`draw` microbenchmark to the phase 2 and phase 3 Accept (ms per cat at `px=2` and `px>3`).
  2. Extend the baseline to include the README scenario (8 cats, 160%, 3840x2160, 60 fps) at the real resolution, and attribute CPU per process.
  3. Add a manual or scripted real-session run on this Hyprland machine before the plan can say "done". Say the claim "CPU fixed" is untested otherwise.
  4. Add an absolute target (for example, at or under N% of one core at the README scenario) next to the ratio.

**B4. `[profile.release] opt-level = "z"` applies to the new crates.**
- `rust/Cargo.toml:49-55`: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`. This is the workspace root profile, so it covers `cat-engine` and `overlay-native` (members of this workspace, `Cargo.toml:13-15`).
- `opt-level="z"` optimises for size and disables most loop vectorisation and unrolling. The distance-field and blur loops are the hot path. It is the first thing that would make a Rust port lose to JSC's JIT.
- No phase mentions it. `rust/Cargo.toml` is owned by phase 1 only (`phase-1-contract-baseline.md:5`).
- Fix: add `[profile.release.package.cat-engine] opt-level = 3` (and for the host's blit and raster dependencies, `tiny-skia`) in phase 1, and say so. Check `panic = "abort"` against the audio thread and the "crash means exit" fallback design (that part is probably fine and intended).

**B5. Success checks that would not catch a wrong port, or that would go red on a right one.**

- **End-to-end visual check (`phase-6-measure.md` item 2).**
  - It applies the per-pixel C4 rule on a live `mode: sleep` capture. Sleep mode animates: breathing and a `zzz` fx whose phase is time-driven (`rig.js` `drawFx`, `ph = f.phase`).
  - There is also a settle time into `lieDown` and `sleep`. Wall-clock capture phases will not line up between WebKit and native.
  - So the per-pixel rule goes red on a correct port, and the implementer then loosens it. Silhouette IoU >= 0.9 alone would pass a wrong colour and wrong shading.
  - Fix: freeze time (drive the same seeded clock or pose) in both renderers, or use only `showOutline`/static pose captures. State what the capture would fail on.

- **Toast golden is hand-authored.**
  - The toast is DOM/CSS (`index.html:28-53`, `box-shadow`, CSS transition). `render-goldens.mjs` uses `@napi-rs/canvas` (`contract.md:75`), which has no DOM.
  - So the "golden" for the toast is whatever the script author draws, which breaks D4 ("never hand-made", `README.md:148`).
  - Fix: capture the toast from a real WebKit or Chromium page render of `www/index.html` at the three fade times.
  - Font: the CSS stack is `"Segoe UI", system-ui, sans-serif` (`index.html:36`). Say how cosmic-text resolves it and what happens if no font is found (it would silently draw nothing). Add a test for a missing font.

- **Coverage holes in goldens.**
  - The goldens are at "scale 1, DPR 2" (`contract.md:73`). `draw()` switches paths on `px = scale * |transform|` (`rig.js:1704-1706`): `hi = px > 3`, grid step, slice count, and `gs` (`rig.js:716`).
  - DPR 1 (`px=1`) and any `scale >= 2` at DPR 2 (`px>3`) take different code, including `build(sk,pose,true)`. The user-facing config allows scale up to 3.0 (`config.rs:97`), and the README run used 160%.
  - Also `config.rs:166-167` defaults `show_outline: false`, `show_shadow: false`, while JS defaults are true (`pet-app.js:45-47`). Which option set the goldens use is not stated, and both must be covered.
  - Fix: cover `px` in {1, 2, >3}, and outline and shadow on and off.

- **Damage check does not model buffer age.**
  - The damage golden compares "two frames, second drawn only into dirty rects" to a full redraw (`contract.md:75`). A real `wl_shm` pool of 2 buffers rotates, so each buffer is two frames old.
  - Correct damage for a buffer is the union of the last two frames' rects, plus clearing each rect to transparent before drawing (JS did a full `clearRect`, `pet-app.js:1029-1033`). The plan states neither.
  - The sole defence is `catBox` (`pet-app.js:1024-1027`: -130..+130 x, -180..+88 y). No test proves cat extents stay inside it; bubble, stretch poses and fx may not. The JS never needed it, because the whole canvas was cleared each frame.
  - Fix: add an extent test (render all poses and fx into a full canvas and assert nothing is outside the damage box). Add buffer-age handling for a rotating pool, with a test that rotates 2-3 buffers. Define what happens when both buffers are still held by the compositor.

- **"Cargo test in CI on every PR" is not wired.**
  - README says the loop is "`cargo test` in CI on every PR (release.yml has none today; phase 5 adds the Linux test step)" (`README.md:208`).
  - `release.yml` triggers only on `workflow_dispatch` and `push: tags v*` (`.github/workflows/release.yml:7-10`). There is no PR trigger.
  - So the JS-hash tripwire and the golden tests run only at release time, after the drift has landed. The self-improvement loop's guard is present but not wired.
  - Fix: add a PR/push-triggered Linux test job (the Accept scripts for contract, render, behaviour).

**B6. Pixel format and swizzle.**
- Phase 4: `wl_shm` pool of 2, ARGB8888 premultiplied (`phase-4-wayland-host.md`). The engine draws with `tiny_skia::PixmapMut` (`contract.md:49-54`), which is RGBA byte order.
- `ARGB8888` on little-endian is B,G,R,A in memory. Drawing directly into the shm bytes swaps red and blue, so orange cats turn blue.
- The plan neither swizzles per dirty rect (a cost) nor requests `Abgr8888` (optional, so not guaranteed).
- The headless smoke runs against the stub `World`, which draws nothing, so phase 4 cannot catch it. Only a working per-pixel check in phase 6 would.
- Fix: decide between `Abgr8888` (with ARGB8888 fallback swizzle) and a swizzle in the blit. Add a one-colour test of the final shm bytes.

## Non-blocking notes

**N1. Ledger row 4 says REPLACE, but the JS stays.**
- It stays for Windows and macOS, for VRM, and as the Linux fallback (D6, D-U2).
- The result is two permanent implementations of about 5.3k lines of cat behaviour. That conflicts with the SSOT principle.
- The SHA tripwire (`contract.md:68-69`) makes any www/ edit red in the Rust suite, which couples Windows/macOS-only changes to the Linux port. Once wired to PRs (B5), that is a standing maintenance cost.
- Decide explicitly who ports JS changes and how it is surfaced. This is a user decision (AskUserQuestion), not a reviewer decision; D-U1..D-U3 do not cover it.

**N2. Watchdog false positives.**
- `watch_frames` uses a stall threshold of under 10 frames/s (`overlay-gtk4/src/overlay.rs:190-225`, integer division `frames/CHECK_SECS`). It counts GTK's tick callbacks, which run at display refresh regardless of the page's cap.
- The native port counts frame callbacks, which it requests only when it draws, and so are capped by `maxFps` (`phase-4-wayland-host.md`). `maxFps` allows 10..240 (`config.rs:221`). At maxFps 10 to about 12, the watchdog fires every 30 s.
- While the screen is locked or the surface hidden, there are no frame callbacks. A lost frame callback after unlock would also stall a plain "wait for the callback" design. Keep a timer fallback commit, and scale the threshold to the cap.

**N3. Deps and workspace wiring, D8.**
- "Phase 1 declares every new crate" is hard to satisfy before code exists. Items listed (`contract.md:79-80`) omit likely needs: a PNG decoder for golden diffs (tiny-skia `png-format` feature, or `png`), `sha2` for the JS-hash test, `calloop`/`calloop-wayland-source`, `wayland-protocols`/`wayland-client` directly for xdg-output, `memmap2`/`rustix`.
- A lane that "stops and reports" for a missing crate blocks on the root.
- Add a phase-1 smoke that builds a dummy file touching each planned crate's API.
- `default-members` (`rust/Cargo.toml:14`) currently lists `.` and `overlay-gtk4`. The plan says only "add to members". If the packaging builds with `cargo build --release --locked` from `rust/` (`build-deb.sh:29`, `PKGBUILD:21`), the new binary is built only if it is in `default-members`. Phase 5 does not own `rust/Cargo.toml`.
- If `overlay-native` is in `default-members`, the Windows and macOS release jobs build it, unless it is cfg-gated like `overlay-gtk4` (`rust/overlay-gtk4/src/main.rs`, empty non-Linux `main`). State the gating and the `default-members` decision, since "Windows/macOS unchanged" depends on it.

**N4. Lane budgets look tight.**
- `maxTurns: 90` for the render leaf (dense 1.4k-line `rig.js`, goldens iterating) and for the behaviour leaf (about 3.5k JS lines plus trace parity), and 60 for the host leaf.
- The plan's own sizing note is "P(all land)=0.512" and the CLI backtest "took 1.78x longer than this figure, hit 2/10" (`README.md:101,133`). Consider a milestone checkpoint file per lane.

**N5. Test fixtures in phase 4 are unowned.**
- `accept-host.sh` needs "a test client below" that records clicks, and a "bare socket" Wayland server without layer-shell to prove exit code 10 (`phase-4-wayland-host.md`). `phase-1` builds Sway but no such client or no-layer-shell compositor; Sway always has layer-shell.
- Either the exit-10 path is unverified, or the lane must write a mini compositor.
- Phase 6 item 4 forces exit 10 via a "test flag" in the shipped binary, which tests the main-app fallback, not the native detection path.
- `sway`, `swaymsg` and `grim` are present on this machine (checked with `which`), so the harness is feasible. Omarchy itself runs Hyprland.

**N6. MP3 gapless decoding.**
- The sounds carry a LAME `Info` header (`www/engine/sounds.js:3` begins `...TLavf60...Info`). WebAudio trims encoder delay and padding, and the loop starts (`sounds.js:18`) assume that.
- Symphonia needs gapless enabled, or the 0.1 s loop points are offset by about 1100 samples. Add a test comparing decoded sample count and the loop start against the browser's buffer.

**N7. Fractional scale.**
- Integer `buffer_scale` capped at 2 versus WebKit's fractional DPR (up to 2). At 1.5x, the compositor resamples, so the native cat looks slightly softer than the baseline. The visual check would show this as pixel deltas. Name it as a known gap, or add `wp_fractional_scale_v1`.

**N8. Memory.**
- Full-output ARGB buffers x2 at scale 2 on 3840x2160 are about 133 MB (the plan notes about 20 MB at 3440x1440 x1). Ensure startup and resize allocate and clear lazily. A per-cat sub-surface design would cut memory and clear cost but changes input and z-order; not requested, just worth noting.

**N9. tiny-skia capability is unverified.**
- The plan says Canvas ops "map 1:1" (`README.md:73`). Two `createRadialGradient` sites exist, `rig.js:993` and `rig.js:1083`. The first has a start radius of 4 and non-concentric centres, `(hq.x-10, hq.y-16, r=4)` to `(mid, r=72)`.
- I could not check whether tiny-skia 0.12 can express a two-point conical gradient with a non-zero start radius; I did not look it up (no Context7 tools in this thread, and no crate source on disk). Treat it as unverified.
- It matters for all coats with `shadeTop`/`shadeBot` (all `styled` coats). Verify before phase 2 starts; a spike belongs in phase 1.

**N10. Contract file ownership.**
- With B2 the contract needs revisions, and the rule that lanes never edit it plus the "Owner re-briefs" mechanism (`contract.md:3`) makes mid-flight changes expensive. Freeze it only after the B2 fixes and a skeleton compile of the stubs against all three lane briefs.

**N11. Minor.**
- The `ready` line is "once the first frame is committed" (`contract.md:24`), but `h.set_rect(bounds)` is sent right after spawn (`rust/src/main.rs:291`). Specify whether the native process waits for `r` before mapping, to avoid a flash on the wrong output.
- The README's `Fast Protocol d:` flag semantics (1 = Alt, 2 = direct yarn hit, `pet-app.js:1517-1531`) are not documented in the contract; the behaviour lane can read them but the C1 table does not list them.

## Answers to your six questions

1. **All JS behaviour accounted for?** Mostly, but not entirely. Missing or unowned:
   - Yarn drawing and ripple drawing (`pet-app.js:307-376`, `:1036-1048`).
   - Resize, spawn centring and `placePet`/`spawnSpot`/`nearMain` (`pet-app.js:1206-1263`).
   - The full sound loop semantics and master gain.
   - Frame-order and depth-sort rules sit inside "orchestration" with no explicit line.
   - Everything else I traced (state machine, social, follow, fetch, drag, yarn physics, extra cats, actions) is listed.
2. **Is the C1 contract complete?** The command set is right, and the exit codes are new and sensible. The envelope shapes, `{silent, config}` and `{action, payload}`, are not documented (B2.4). The `d:` flag bits are missing (N11). The `v:` meaning is misread in phase 4 (B2.3).
3. **Are the success checks real?** Partly. Good: dump-edit-goes-red, JS-hash, `exits non-zero on any miss`. Weak or wrong: B5 (phase-6 visual, toast golden, coverage, damage, CI trigger), f32 in the trace (B2.5), and the CPU target (B3).
4. **tiny-skia CPU raster over wl_shm: sound?** The choice is sound for this workload: small sprites, damage-only, and no GPU variance. The unproven part is the number. The cost model is absent, the opt-level pessimisation (B4) is a real risk, the ARGB swizzle (B6) is a real bug, and a gradient capability is unverified (N9). A GPU path is premature, but the plan must provide an early per-cat budget so that decision is made in phase 2, not phase 6.
5. **Are file ownerships independent?** Largely yes: render, behaviour and host sources are disjoint, and behaviour does not call `rig.js` (only `CatRig.ELEVATION` and `CatRig.COATS`, `controller.js:39`, `pet-app.js:6,438,1268,1300`). Weak spots: `Cargo.toml`/`Cargo.lock` and the default-members decision (N3), the shared `contract.rs`, and the unowned yarn/ripple draw that would pull behaviour into render (B2.1).
6. **Stand-ins instead of repo assets?** No stand-ins for coats or sounds: both are dumped from the original (`contract.md:64-69`). The exception is the toast "golden", which is effectively hand-drawn (B5). The toast font is the system font as in the CSS, not a repo asset; pin that down. No missing assets found for the cat path.

## What would turn this into APPROVE-WITH-CHANGES

B1 (pack), B2 (contract rev), B3 (cost model and real-session measurement), B4 (profile), B5 (check redesign), B6 (pixel format), then re-review of the updated contract only.
