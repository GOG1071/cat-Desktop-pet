# Progress: 1-render (phase 2)

## Done
- Port of rig.js (skeleton, slices, distance-field skin, shadow, stripes, designer coat, face, rims, fx, bubble, bones),
  yarn.draw and drawRipple on tiny-skia, in `rust/cat-engine/src/render/` (coats read from `assets/coats.json`).
- Contract change applied (PR #9): `draw_item` translates a cat to `DrawOpts.x/.y`; the MEOW bubble is clamped to `view`
  (converted to cat-local px as `rig.js:1723` does).
- Toast (`render/toast.rs`): cosmic-text pill, 1 px ring, blurred drop shadow (gaussian, sigma 12), CSS `ease` fade and 12 px
  slide, centred 36 px from the bottom. Font = "Segoe UI" if installed, else the family `fc-match system-ui` names (cosmic-text's own
  sans-serif is the fixed "Open Sans", not fontconfig), else no text + one log line. `render::toast_state` (opacity, slide) is public for the curve test.
- Tests: `render_golden.rs` (1592 cat + 32 yarn + 6 ripple goldens: worst 0.43% over 24 vs limit 0.5%, all IoU >= 0.98; toast golden
  1.78% of pixels over 24 against the WebKit PNG; ease curve; hidden states; missing font), `render_extents.rs` (1260 renders, all coats, all
  poses, fx on, 8 yaws, scale 1 and 1.5: measured [-86, -136, 85.5, 29.5] inside CAT_BOX [-130, -180, 130, 88]).
- Deliberate break: outline offset 3.1 -> 4.1 in `cat.rs` turned the golden test red (186 of 1630 outside tolerance); restored.

## Budget (C4.6): MISSED, reported not loosened
`draw_item` per cat, release (opt-level 3, fat LTO), pinned to one P-core, outline+shadow+fx on, 8 README coats, scratch pixmap of the damage box:

| px | cats | p50 ms | p95 ms |
|---|---|---|---|
| 1.6 (budget px) | 1 | 2.77 | 3.44 |
| 1.6 | 8 | 2.47 | 3.43 |
| 2 | 1 / 8 | 2.95 / 2.94 | 2.98 / 3.31 |
| 3.2 | 1 / 8 | 9.1 / 9.1 | 10.5 / 10.7 |

Budget is 0.35 ms p95 at px 1.6: about 7x over (p50 ~2.4 ms when the core is quiet). Phase times at px 1.6 (one-off instrumentation, removed):
shadow + back fx + build ~0.6 ms, skin (distance field) ~0.5, designer/stripes ~0.8, face ~0.1, rims ~0.1, collar ~0.2, traces ~0.17, rest small.
No single hotspot gets to 0.35: needs the root's call (cache fields while a pose is unchanged, cut slices, or option C), per README risk row.

## Found
- Ripple goldens match only with `t + 1/60`: manifest `t` is one frame short. `RIPPLE_T_CORRECTION` stays in the test; fixing it at the source
  means regenerating the ripple goldens (needs the JS toolchain); not done. Note for the plan owner.
- `Cargo.toml` needed a `[[bench]] harness = false` stanza for `benches/render_bench.rs` (a file outside the lane's Owns list).
- Toast width: ours 138 px vs WebKit 140 px (text advances differ by ~2 px); glyph fringes differ, so the toast tolerance is 2% of pixels (not the 0.5% of the drawings).
