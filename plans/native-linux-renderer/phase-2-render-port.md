# Phase 2: Render port (lane render)

Lane: render
Depends-on: 1
Steps: lane-decides
AI wall-clock: 10 h
Owns: `rust/cat-engine/src/render/`
Creates: `rust/cat-engine/tests/render_golden.rs`, `rust/cat-engine/tests/render_extents.rs`, `rust/cat-engine/benches/render_bench.rs`, `rust/cat-engine/tests/accept-render.sh`, `plans/native-linux-renderer/progress/1-render.md`
Accept: `bash rust/cat-engine/tests/accept-render.sh`
Tree node: `tree/1-render.md`

## Goal

Replace the stub bodies in `src/render/` (signatures stay) with a tiny-skia port that matches the JS goldens (C4.1) and
meets the per-cat draw budget (C4.6).

- Cat: FK + two-bone IK (`rig.js:300-545`), slices (`build` :545), distance-field skin (`rig.js:710-845`), the `px`
  switch (`hi = px > 3`, slice step, grid `gs`, `rig.js:1704-1716`), draw order of `draw` (`rig.js:1701-1732`): shadow
  :671, outline, fill, clipped stripes :925 and designer coat :987, collar :1236, face :1326, rims :848, bubble :1575,
  fx :1611, bones :1685. Both radial gradients (`rig.js:993`, `:1083`). Coats from `assets/coats.json` only.
- Yarn: `yarn.draw` (`www/pet-app.js:307-376`): shadow, outline, clipped sphere with 3D-rotated strands, tail path.
- Ripple: `drawRipple` (`www/pet-app.js:1036-1048`).
- Toast: pill, shadow, text via cosmic-text, `ease` fade and 12 px slide over 0.22 s, centred, 36 px from the bottom
  (`www/index.html:28-53`); missing-font path logs and draws the pill (C4.2).
- `draw_item` draws in surface-local CSS px times `dpr`, offset by `origin`, so the host can draw into a small scratch
  pixmap per damage rect.

Tests: `render_golden.rs` (every C4.1 image, the toast golden in its shown state, the toast curve, the missing-font
case); `render_extents.rs` (every pose, fx and bubble stays inside `CAT_BOX`, C4.5). `render_bench.rs` (release profile)
prints p50/p95 `draw_item` ms per cat at px 1.6, 2 and 3.2. `accept-render.sh` runs both tests and the bench and FAILS
when p95 at the README-scenario px exceeds 0.35 ms (C4.6): that is the early signal, reported to the root with the
numbers, not loosened by the lane. Progress notes go to `progress/1-render.md` at each milestone.
Ends at "branch pushed, report to the lead" (D7). Never touches `src/behaviour/`, `src/world.rs`, `src/lib.rs`, `src/contract.rs`.
