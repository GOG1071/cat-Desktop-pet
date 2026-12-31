# Progress: 1-render (phase 2)

## Done
- Port of rig.js (skeleton, slices, distance-field skin, shadow, stripes, designer coat, face, rims, fx, bubble, bones),
  yarn.draw and drawRipple on tiny-skia, in `rust/cat-engine/src/render/` (coats read from `assets/coats.json`).
- `tests/render_golden.rs`: 1592 cat + 32 yarn + 6 ripple goldens. All cats and yarn match first run (worst 0.43% over 24).
- Ripple goldens match only with `t + 1/60`: the manifest `t` is one frame short (reported).

## Found, not fixed (contract frozen)
- `Item::Cat(Pose, DrawOpts)` has no screen position and `DrawOpts` has no `view`: draw_item draws the cat with its ground
  point at the surface origin. Needs a contract change (x, y in DrawOpts) before the host can place cats.

## Todo
- toast (cosmic-text), render_extents.rs, render_bench.rs, accept-render.sh, deliberate break, budget numbers.
