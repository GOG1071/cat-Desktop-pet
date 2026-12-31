# Contract: native Linux overlay (cat-engine + overlay-native), rev 2

Owner: plan author / phase 1 (tree root). Lanes never edit this file; a change request goes to the Owner, who
re-briefs. Frozen at the end of phase 1, after the stub crates compile and `dep_smoke` passes (N10): see `## Freeze` at the end.
Checked by `rust/cat-engine/tests/contract_test.rs` (phase 1).

## C1. Process protocol (REUSE)

`rust/overlay-native` (binary `CatCursorPetNative`) takes the same argv (`--data-dir <dir>`), stdin commands and
stdout lines as `rust/overlay-gtk4`. Sources: `rust/src/overlay.rs:20-30,196-233` (main side),
`rust/overlay-gtk4/src/overlay.rs:28-32,144-184` (helper side). It does not serve `pet://` or `/vrm/` assets
(`rust/overlay-gtk4/src/overlay.rs:34-56,110-113`); VRM stays on the WebKit helper (D-U2).

stdin, one command per line:

| Cmd | Payload | Meaning (JS today) |
|---|---|---|
| `f m:x,y` | global physical px | cursor move (`www/pet-app.js:1484`) |
| `f d:btn,x,y,flag` | flag bit 1 = Alt held, bit 2 = direct yarn hit | press (`pet-app.js:1517-1531`) |
| `f u:btn,x,y` / `f w:dx,dy` | | release / scroll (`:1574`, `:1587`) |
| `f v:loud` | `loud` 0/1 | a meow trigger for EVERY cat, louder when 1 (`pet-app.js:1593-1598`); not a volume |
| `f b:l,t,w,h` | physical monitor bounds | (`pet-app.js:1600-1609`) |
| `c <json>` | `{"silent":bool,"config":{<all Settings keys, camelCase>,"toast"?:string}}` (`rust/src/overlay.rs:20-26`) | `applyConfig` (`pet-app.js:1297-1362`); `silent` suppresses the toast, in-config `toast` shows one (:1350-1362) |
| `a <json>` | `{"action":name,"payload":value\|null}` (`rust/src/overlay.rs:28-30`) | meow, purr, spinFall, stretch, roll, sleep, pawBoth, loading, tossYarn, demoYarn; `toast` with payload `{text}` (`pet-app.js:1365-1410`) |
| `r x y w h` | output geometry | place the surface on that output (`overlay-gtk4/src/overlay.rs:148-156`) |
| `y x y r [...]` / `y -` | | input region = yarn circles / empty (`overlay-gtk4/src/overlay.rs:58-72,157-162`) |
| `v 0\|1` | | visible |
| `q` or EOF | | quit |

Settings keys (serde camelCase of `Settings`, `rust/src/config.rs:129-160`): coat, scale (0.2-3.0, :97), sound,
soundVolume, yarnEnabled, mode, reactClicks, reactScroll, reactShake, clickRipples, showOutline, showShadow, showBones,
maxFps (0 or 10-240, :221), renderer, lastMonitor, extraCats (each `{coat,mode,scale}` or a bare coat string, :226),
cursorOffset, petKind, vrmModel, plus host-only keys the engine ignores. The main app sends the full config on
`ready` (`rust/src/main.rs:774-797`), so Rust `Settings::default()` is authoritative (outline and shadow default OFF,
`config.rs:176-177`, while the JS literal says ON, `pet-app.js:44-45`).

Startup: the native process does not map until the first `r` (main sends it right after spawn,
`rust/src/main.rs:295`); after 2 s with no `r` it maps on the output under the cursor and logs it. `ready` is printed
once the first frame is committed. stdout lines: `{"t":"ready"}`, `{"t":"log","msg"}`,
`{"t":"yarn","x","y","r","balls":[[x,y,r]..],"cw","ch"}` (`pet-app.js:1053-1066`).

Exit codes: 0 normal; 10 no wlr-layer-shell global; 11 Wayland connect failed; 12 no usable shm format; other non-zero
= crash (`panic = "abort"` included). One `log` line with the reason comes first.

Test-only environment (read once at start, logged when set, never set by the main app): `CATPET_TEST_CLOCK=<ms>:<seed>`
freezes the engine clock at `<ms>` and seeds the PRNG; `CATPET_TEST_EXIT=<code>` exits with that code before connecting.

## C2. Engine API (`rust/cat-engine`, no Wayland/GTK deps)

Phase 1 writes `src/lib.rs` (module lines; phase 1 only), `src/contract.rs`, and STUBS with final signatures in
`src/render/mod.rs`, `src/behaviour/mod.rs`, `src/world.rs`. Lanes replace bodies, never signatures.

Numbers: **f64 everywhere in `behaviour/`, `world.rs` and `contract.rs`** (JS is f64); f32 only inside `render/`
at the raster boundary.

```rust
// contract.rs
pub struct Rect { pub x0: f64, pub y0: f64, pub x1: f64, pub y1: f64 }       // surface-local CSS px
pub const CAT_BOX: [f64; 4];      // cat damage box at scale 1 relative to the ground point; the box at scale s is each value * s; measured in
                                  // phase 1 (C4.5) + 4 px, never below the JS catBox -130,-180,130,88 (see tests/golden/extents.json)
pub struct Pose { /* mirrors www/engine/pose.js rest(): root, pelvis, chest, head, earL/R, legFL/FR/BL/BR, tail, eyes, mouth, spinner, shadow, fx;
                    serde camelCase, legs renamed explicitly to pose.js's legFL/legFR/legBL/legBR; Pose::rest() == pose.js rest(), both checked by contract_test */ }
pub struct DrawOpts { pub x: f64, pub y: f64 /* ground point, surface CSS px */, pub view: Rect /* [0,0,W,H], bubble clamp */, pub coat: String, pub scale: f64, pub px: f64, pub outline: bool, pub shadow: bool,
                      pub bones: bool, pub fx: Fx }                            // opts of draw(ctx,pose,opts), rig.js:1701, as drawPet passes them (pet-app.js:1094-1103)
pub type Fx = bool;               // opts.fx !== false (rig.js:1701): only switches the effect layers; strengths are Pose::fx
pub struct YarnView { pub x: f64, pub y: f64, pub z: f64, pub r: f64, pub m: [f64; 9] /* spin MATRIX b.m, row-major (the JS keeps no quaternion) */,
                      pub tail: Vec<(f64, f64)> /* (x, z) floor points */ }   // what yarn.draw reads, pet-app.js:307-376; colours are constants of the drawing
pub struct RippleView { pub x: f64, pub y: f64, pub s: f64, pub t: f64 }    // drawRipple, pet-app.js:1036-1048
pub struct ToastView { pub text: String, pub shown_ms: f64, pub hide_ms: Option<f64> }   // pet-app.js:99-105
pub enum Item { Cat(Pose, DrawOpts), Yarn(YarnView, bool /*outline*/, bool /*shadow*/), Ripple(RippleView) }
pub struct Frame { pub items: Vec<Item> /* already sorted back to front */, pub toast: Option<ToastView>,
                   pub dirty: Vec<Rect> /* this frame's boxes: CAT_BOX, yarn box2, ripple, toast */ }
pub enum HostCmd { Fast(String), Config { silent: bool, config: serde_json::Value }, Action { action: String, payload: serde_json::Value },
                   Resize { w: f64, h: f64, scale: f64 } /* logical surface size + buffer scale */, Visible(bool) }
pub struct LoopState { pub name: String, pub on: bool, pub rate: f64, pub gain: f64, pub fade_in_s: f64, pub fade_out_s: f64 }
pub struct OneShot { pub name: String, pub rate: f64 /* random vary already applied */, pub gain: f64, pub stop_on_change: bool }
pub struct AudioFrame { pub enabled: bool /* cfg.sound */, pub master_gain: f64 /* cfg.soundVolume */,
                        pub loops: Vec<LoopState> /* purr, roll, sleep: every frame */, pub one_shots: Vec<OneShot>,
                        pub stop_one_shots: Vec<String>, pub hush: bool /* 0.05 s fade-out of all loops */ }
pub struct StepOut { pub frame: Frame, pub audio: AudioFrame, pub yarn_msg: Option<serde_json::Value> }
// render/mod.rs  (render lane)
pub fn draw_item(pm: &mut tiny_skia::PixmapMut, item: &Item, origin: (f64, f64), dpr: f64);
pub fn draw_toast(pm: &mut tiny_skia::PixmapMut, t: &ToastView, now_ms: f64, surface_w: f64, surface_h: f64, origin: (f64, f64), dpr: f64);
// world.rs  (behaviour lane)
impl World { pub fn new(seed: u64) -> World; pub fn apply(&mut self, cmd: &HostCmd, now_ms: f64);
             pub fn step(&mut self, dt: f64, now_ms: f64) -> StepOut; }
```
- Drawing order is the JS rule, done in `World` (`pet-app.js:1190-1202`): key `c.y` for cats, `b.z*SE` for yarn,
  `c.y - 0.5` when the cat holds or lies on it (`yarnUnder`); sort ascending. The JS draws every click ripple BEFORE
  that sorted list (`pet-app.js:1184-1189`), so ripples are under all cats and balls: `World` puts `Item::Ripple` first in
  `Frame::items`, then the sorted cats and yarn.
- `World::step` never draws; the host composes `Frame` with `render::draw_item` (D9).
- Coordinates: surface-local CSS px after `toLocal` (`pet-app.js:1004-1010`); the host multiplies by the buffer scale.
- RNG: one seeded PRNG (mulberry32) replaces every `Math.random` (pet-app.js 29 sites, pet-social.js 10,
  controller.js 2), in JS source call order, including the sound draws (`pet-app.js:459,499-500`); sounds are treated
  as always decoded (`ready(n)` true) on both sides, so the stream does not depend on async decode.
- Audio semantics the host must reproduce (`pet-app.js:401-533`): loop on = linear ramp to `gain` over `fade_in_s`
  from the `loopStart/loopEnd` points (`sounds.js:18`); loop off = exponential decay, time constant `fade_out_s/3`, stop
  at `2*fade_out_s`; `hush` = off with 0.05 s; master gain set every frame; `enabled=false` hushes all.

## C3. Assets (original-first)

- Coats: `rust/cat-engine/assets/coats.json`, dumped from `COATS` (`www/engine/rig.js:36-284`, 22 coats) by
  `tools/golden/dump-assets.mjs`. Sounds: `assets/sounds/*.mp3` + `loops.json` from `www/engine/sounds.js:3-18`.
- Each dump carries a hash of its own content; `contract_test.rs` fails on a hand-edited dump (blocking).
- JS drift is surfaced, not blocking: CI runs `dump-assets.mjs --check` and prints a `::warning::` when `www/engine/`
  or `www/pet-*.js` changed without a regenerated dump or golden (D10). Windows/macOS edits never go red on it.

## C4. Fidelity and budgets

1. Render goldens (from the current JS via `@napi-rs/canvas`): 22 coats x key poses (stand, walk mid-stride, sit x 5,
   lieDown, sleep, stretch, roll, pawBoth) at px 1, 2 and 3.2 (the `hi` path, `rig.js:1704-1716`), outline and shadow
   both off (Rust default) and both on; yarn ball at 4 spins, with and without tail, outline/shadow on/off; ripple at
   t = 0, 0.24, 0.47 s. Tolerance per image: <= 0.5% of pixels with any channel delta > 24 (premultiplied RGBA), alpha
   IoU >= 0.98. One case covers the `rig.js:993` two-point conical gradient (start radius 4).
2. Toast golden: captured from the REAL WebKit page (`www/index.html` in the GTK4 helper under headless Sway, `toast`
   action) in the fully-shown state; fade uses CSS `ease` = cubic-bezier(0.25, 0.1, 0.25, 1) over 0.22 s, checked as a
   curve test, not pixels. Font: cosmic-text resolves `"Segoe UI", system-ui, sans-serif` like fontconfig
   (`fc-match` result recorded with the golden); no font found = one `log` line and the pill without text, never a
   silent blank.
3. Clips: every clip sampled at 60 Hz equals the JS sample within 1e-9 (f64).
4. Behaviour: 6 scenarios (follow, roam, social with 3 cats, yarn toss, drag, toast+sound) x 20 seeds x 10 s. Equal
   = same transitions as (kind, order) with times within one frame, same audio frames, positions within 0.5 px. A seed
   whose first divergence is a threshold compare within 1e-9 is reported as an ulp flip (libm vs JSC), not a failure;
   more than 2 such seeds of 120 fails.
5. Extents: phase 1 renders every clip, pose, fx and bubble through the JS into a full canvas and records the real
   bounding box per scale; `CAT_BOX` = that box + 4 px. The render lane asserts no native pixel falls outside it.
6. Budgets (provisional, release profile, this machine): per cat at the README scenario px, `draw_item` p95 <= 0.35 ms,
   `World::step` per cat p95 <= 0.05 ms, host compose+blit per cat p95 <= 0.1 ms. Whole helper <= 25% of one core, and <= 25% of the WebKit helper tree, at
   the README scenario (8 cats, 3840x2160, size 160%, 60 fps). A miss in phase 2 or 3 stops the lane and reports.
7. Dependencies (D8): phase 1 declares every planned crate and proves each with `dep_smoke`: tiny-skia (png-format),
   cosmic-text, serde_json, sha2; smithay-client-toolkit, calloop + calloop-wayland-source, wayland-protocols
   (xdg-output, wlr), memmap2/rustix, rodio + symphonia (mp3, gapless). A lane needing another crate stops and reports.

## Phase 1 artifacts (formats the lanes read)

All produced from the CURRENT `www/` by `tools/golden/` (Bun + `@napi-rs/canvas`), committed, hash-checked by `contract_test`.
`bash tools/golden/accept-phase1.sh --regen` rebuilds them; a lane never regenerates to make a red test pass.

- `rust/cat-engine/assets/coats.json`, `assets/sounds/*.mp3`, `assets/sounds/loops.json` (C3). Self hash: the file's first
  key is `"sha256"`, the SHA-256 of the file's bytes with that value replaced by 64 zeros.
- `tests/golden/manifest.json`: `poses` (pose name -> JS pose object, incl. `@rest`), `entries[]` with `file`, `sha256`,
  `kind` = `cat | yarn | ripple | frame` and the parameters to re-render it. Cat images: canvas = `view` (CSS box
  -150,-210..150,110 around the ground point) x px, drawn at scale 1, yaw -pi/4 unless the pose name says `@yawN`;
  `px` is the device scale (1, 2, 3.2); `outline` and `shadow` are both on or both off. Yarn: `ball` is the exact `b`
  state. Ripple: `t` is the page's own accumulated `r.t`, `(x, y, s)` the ripple, cropped 120x60 CSS px around it, the cat
  not drawn. Frame: whole 1920x1080 surface at dpr 1 after 5 s of a scenario at seed 1, with the recorded inputs.
- `tests/golden/extents.json` (C4.5) and `tests/golden/js-draw-time.json` (JS draw time, node + Skia, NOT WebKit).
- `tests/golden/toast/{toast_shown.png,toast_bg.png,toast.json}` (C4.2): real WebKit, crop 780,976 360x100 of a 1920x1080
  output, background black `#000000` (measured: headless Sway shows its `output * bg` colour only when `swaybg` is installed, and it is not here).
- `tests/traces/<scenario>.json` + `manifest.json` (C4.4): 6 scenarios x 20 seeds x 10 s at 60 Hz. Each run holds
  `config0` (the full config sent on `ready`), `inputs[]` (`{f, t, k: fast|config|action|resize, ...}`; apply the inputs
  with `f == n` before stepping frame n+1; `t` is ms since `start_ms`), `transitions[]` (`{t, pet, kind:"state", from, to}`),
  `events[]` (hit, meow, ready), `audio[]` (the WebAudio calls the page made: connect, set, start, stop, ramps, with the
  buffer name), `toast[]`, `yarn_msgs[]` and `samples[]` every third frame (`pets[i] = [x, y, state, hotspotX, hotspotY]`,
  `yarn[i] = [x, y, z]`). The page clock starts at `start_ms` = 1000; the PRNG is mulberry32(seed).

## Freeze

Frozen when `contract_test::contract_is_frozen` passes: it pins the SHA-256 of `contract.md` and of
`rust/cat-engine/src/contract.rs`. A lane that needs a change sends a request to the Owner, who edits the file and re-pins
in the same commit; a red freeze test is never fixed by re-pinning from a lane.
