# Spike: GPU raster (plan option C) for the native Linux cat renderer

Time-boxed spike, branch `spike/gpu-vello`. Code: `rust/spikes/gpu-vello/` (standalone workspace; not a member of `rust/`, root
`Cargo.toml`/`Cargo.lock`, `cat-engine` and `overlay-native` untouched). Machine: RTX 4070 SUPER, NVIDIA 620.85.02 (Vulkan),
Hyprland 0.57.2, i5-14600KF. Binary: `gpu-vello-spike bench|golden|layer`, release, opt-level 3.

Crates (crates.io API, retrieved 2026-12-31): vello 0.12.1 (needs **wgpu 30**, not the 31.0.1 the README cites; 31 is not usable with vello yet),
wgpu 30.0.2, smithay-client-toolkit 0.21.1, raw-window-handle 0.6.2, peniko 0.6.1.

## What was built

The whole cat drawing runs on vello with **no change to the drawing code**: the 13 render modules of `cat-engine/src/render/`
are copied unchanged (only `coat.rs` colour type and the asset path differ) and `canvas.rs` (the Canvas2D-shaped layer over
tiny-skia) is replaced by a layer with the same API that records into a vello `Scene` (paths, fills, two-point radial gradients,
round-cap strokes, `clip()` = vello clip layer popped by `restore`). So body, skin outline, shadow, back and front fx, designer,
stripes, face, rims, collar, yarn and ripple all draw. Not ported: toast (cosmic-text into a pixmap).

**The distance-field skin was NOT moved to the GPU.** `volumes.rs`/`field.rs` (solve, build, marching trace into loops) is the
unchanged CPU code; it produces the outline paths, vello rasterises them. This is the cheap hybrid: only the rasterisation moves.

## 1. Feasibility

| Check | Result |
|---|---|
| Vulkan on NVIDIA 620.85.02, offscreen compute (vello) | works, no display needed (so also usable without a compositor) |
| Layer-shell surface via sctk + `create_surface_unsafe(RawHandle)` | works: surface created, configured 640x400, frames accepted at 60.5 fps (Fifo) |
| Surface alpha modes offered | `[Opaque, PreMultiplied]`; formats Rgba8UnormSrgb, Bgra8UnormSrgb, Rgba8Unorm, Rgba16Float, Bgra8Unorm, Rgb10a2Unorm; present Mailbox, Fifo, Immediate. `PreMultiplied` configured OK. |
| Vello output alpha | **straight**, not premultiplied (golden compare: straight reading 0.032% vs premultiplied 0.046% over). The blit to the surface must multiply rgb by a (done in `layer.rs`, 3-line WGSL). |
| See-through background and edges on the real screen | **NOT VERIFIED (blocked)** |
| Click-through (empty input region) | **NOT VERIFIED (blocked)** |

Why blocked: `grim` on this session does not show my surface, not even a plain opaque magenta `wl_shm` layer surface (a control
with no GPU involved), and it does not show the Omarchy bar or the windows either (a crop of the top 60 px is wallpaper only), so
screen capture cannot judge compositing here. `hyprctl layers` does list the surface (`cat-gpu-spike`, 200,200 640x400, overlay).
The input test (a `wl_pointer` on the surface, cursor moved over it with `hyprctl dispatch movecursor`, then restored) got 0 events
with an empty region (expected) AND with a full region (positive control failed), so it proves nothing. A human has to look once:
`gpu-vello-spike layer --secs 15` shows a half-transparent red bar, a faint white disc and one cat for 15 s at 200,200 on the
focused output; `--input-full` is the input control.

## 2. Cost (8 cats, 3840x2160, px 1.6 = size 160%, dpr 1, 60 fps, roam-like moving cats, outline+shadow+fx on)

Offscreen render into a 4K Rgba8Unorm texture every frame (no 4K surface present, see below), CPU % = utime+stime of the whole
process from /proc/self/stat over 60 s after 5 s warm-up (all threads, driver threads included), AA `Area`.

| Scenario | CPU, % of one core |
|---|---|
| WebKit baseline (baseline.md (a), whole process tree) | 80.6 |
| Option A as measured: tiny-skia 2.5-3.4 ms/cat x 8 x 60 fps | about 120-160 (computed, not run end to end) |
| **Vello, 8 cats, 4K, 60 fps, 60 s** | **48.9** |
| same, geometry + scene encode only (no GPU work) | 41.1 (20 s) |
| same, one GPU wait per frame (to time the GPU) | 45.1 (20 s) |

Per frame: scene build (solve + distance field + trace + path build + vello encode) p50 6.55 ms / p95 8.1 ms for 8 cats
= **0.82 ms per cat**; `render_to_texture` CPU part 0.49 ms (p95 0.68); **GPU time for the whole 4K frame about 0.6 ms**
(wait after submit p50 0.58, p95 0.69); `nvidia-smi` GPU utilisation averaged 10.3% over the 60 s run. 0 late frames.

So the raster cost is gone (about 2 ms/cat CPU to about 0.06 ms/cat GPU) but **85% of what is left is the CPU geometry**
(0.82 ms/cat against the 0.35 ms budget), which is the part both options share. A 640x400 surface with one cat presented at 60 fps
cost about 11% (including start-up and shader build; same scene offscreen 8.8%), so presenting is small at that size; a 4K
presented surface is not measured (the brief limits live surfaces to small ones). Not measured: start-up cost (vello builds its
compute pipelines at start; seconds-scale on first run unless the pipeline cache is kept), VRAM, behaviour on a scale-1.5+ output.

## 3. Fidelity (golden = the JS render, tolerance 0.5% of pixels over 24, alpha IoU 0.98)

| Golden | pixels delta>24 | alpha IoU |
|---|---|---|
| siamese walk px2 on | 0.032% | 1.0000 |
| siamese walk px1 on | 0.054% | 1.0000 |
| kitsune stand px2 on | 0.052% | 1.0000 |
| tuxedo sit3 px2 on | 0.034% | 1.0000 |
| calico stretch px2 on | 0.052% | 1.0000 |

All with outline and shadow on (so skin, stripes, designer, face, fx). Side-by-side (golden | vello | 4x diff over grey):
`spike-gpu-siamese_walk_px2_on.png`. Not run: the other 1587 goldens, px 3.2, yarn, ripple, MSAA modes. These 5 are close to
the CPU port's numbers; the diff image shows only edge fringes.

## Recommendation: conditional GO

- The numbers favour C over A: 49% vs about 120%+, and below WebKit's 80.6%, with a GPU frame of 0.6 ms and 10% GPU. A cannot
  reach the budget (raster alone is about 2 ms/cat).
- 49% is still not "fixed": the remaining lever is the CPU geometry (0.82 ms/cat; the field is about 0.5 of it per
  progress/1-render.md). Caching the field while a pose is unchanged is common to A and C and should be done in either case;
  with it the 8-cat case should drop well below 49%, but that is an estimate, not a measurement.
- **Condition before committing to a port:** someone at the screen runs `layer` once (see section 1) and confirms see-through
  alpha, edges and click-through on Hyprland+NVIDIA. Alpha mode `PreMultiplied` being offered and accepted is encouraging, not proof.
- Do not do the full port as written: keep tiny-skia as the fallback (no Vulkan, VM, GNOME is out anyway) behind the existing picker.

Effort for the full GPU path (AI wall-clock, estimate): about 10-14 h: wgpu surface and device in `overlay-native` replacing
`wl_shm` + damage ring (premultiply blit, resize, scale, multi-monitor, device lost, 3-4 h); toast text via vello glyph runs
(1-2 h); goldens harness on vello in CI (needs a software Vulkan, lavapipe, 2-3 h); pipeline-cache and start-up (1-2 h);
field cache (2 h, shared with A); frozen-clock capture and the real-session A/B (2 h).

Risks: vello 0.12 pins wgpu 30 (version churn, alpha 0.x API); straight-alpha output needs the extra blit pass; NVIDIA
variance (only this driver tested); a Vulkan surface cannot use `wl_shm` damage, so the whole 4K target is re-rendered every
frame (cheap here at 0.6 ms GPU, but power on laptops/iGPUs untested); vello's compute pipeline build at start-up; two code paths
(GPU + CPU fallback) to keep identical; headless Sway still cannot run the GPU path, so phase 6 style CI measurement needs the real session.

## Reproduce

`CARGO_TARGET_DIR=.../rust/target mise x rust@1.100.1 -- cargo build --release` in `rust/spikes/gpu-vello`, then
`gpu-vello-spike bench --secs 60` (flags: `--cats --w --h --px --fps --aa --sync --build-only`), `gpu-vello-spike golden --file
cat/siamese_walk_px2_on.png --out DIR`, `gpu-vello-spike layer --secs 15 [--input-full] [--shm] [--opaque]`.
