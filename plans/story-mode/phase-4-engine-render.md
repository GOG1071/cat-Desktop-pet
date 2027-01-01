# Phase 4: Pickup sprites and custom coats in the renderer (lane render)

Lane: render
Depends-on: 1
AI wall-clock: 2 h
Owns: `rust/cat-engine/src/render/`
Creates: `rust/cat-engine/src/render/pickup.rs`, `rust/cat-engine/tests/story_render.rs`, `rust/cat-engine/tests/story_render_accept.sh`
Accept: `bash rust/cat-engine/tests/story_render_accept.sh`
AX: n/a because the script is a test wrapper only

## Goal

Draw the two pickups with the existing canvas primitives (`render/canvas.rs`: path, fill, fill_grad, stroke), and
turn a coat spec (contract C4) into a coat the existing cat drawing uses unchanged. No new asset file, no new crate.

## Steps and checks

1. `pickup.rs` `draw_pickup(cx, &PickupView)`: cash = gold coin (radial gradient `#FFE27A` -> `#E0A100`, darker rim
   ring, a lighter inner ring, horizontal squash by `cos(spin)` so it reads as spinning); gem = a 6-point faceted
   diamond (linear gradient `#7FE3FF` -> `#2E7BEA`, two white facet highlights). Both get the soft ground shadow the
   yarn uses when resting, and `alpha` for the fade. Wired into the three `draw_item` arms phase 1 left empty
   (`mod.rs`, `dlist.rs`, `gpu.rs`).
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_render pickup_draws` (renders both
   kinds at px 1 and 2: the centre pixel is opaque and of the kind's hue family, a pixel at 1.6 r is transparent,
   alpha 0 draws nothing). No golden PNG: the look is judged once by eye in phase 7, not pinned.
2. `coat.rs`: `register_spec(spec) -> Result<String, String>`: merge `coats.json[base]` with `palette`, parse with
   `Coat::from_json`, leak into a second `OnceLock<Mutex<HashMap>>` under `spec:<fnv16>`, and `coat(name)` looks
   there after the built-in table. Re-registering the same spec returns the same key without a new allocation.
   `lib.rs::coat_key_for_spec` already calls it (phase 1); this lane does not touch `lib.rs`.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_render spec_coat_recolours`
   (Calico type + Black colour: fur pixel at the body centre equals the black palette fur within 2/255; patches
   still drawn).
3. Extents: a pickup at the largest scale (global size 3.2) draws no pixel outside its dirty box.
   Check: `cargo test --manifest-path rust/Cargo.toml -p cat-engine --test story_render pickup_in_box`

`story_render_accept.sh` runs `story_render`, `render_golden` and `render_extents` (the last two prove the cat drawing
is unchanged).

## Rollback

Revert the lane's commits; phase 1's empty arms draw nothing, and spec cats fall back to their base coat.
