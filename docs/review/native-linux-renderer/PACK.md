# Native Linux renderer for the cat overlay

## What and why

- What: on Linux (Wayland with layer-shell: Hyprland, Sway, KDE), the cats are drawn by a new Rust helper, `CatCursorPetNative`, instead of the GTK4 + WebKit overlay. Plan: `plans/native-linux-renderer/README.md`, contract `plans/native-linux-renderer/contract.md` (rev 2).
- Who: the Linux user of Cat Cursor Pet, who runs it all day on a 4K screen.
- Why now: the WebKit overlay costs ~85% of one core with 8 cats (repo `README.md:38-60`), and the user asked for "native renderer for linux".

## What the user sees and does

1. After the update, nothing looks different: the same cats, 22 coats, poses, yarn ball, ripples, toast and sounds. No WebKitWebProcess runs for the cats.
2. The panel's renderer row (`electron/panel.html:283-289`) still has 5 buttons. The first one is renamed from "Default" to "Native", with the title "Drawn by the app itself, no web engine". OpenGL, Vulkan and Software still use the WebKit overlay; GTK3 is unchanged.
3. Switching renderer shows the toast "Renderer: Native" (`rust/src/main.rs:789`).
4. If the native helper cannot start or crashes, the app restarts the cats with the WebKit overlay for this session and logs why; if that also fails, GTK3. The user sees the cats come back, not the app quitting.
5. Choosing a VRM pet switches to the WebKit overlay (VRM is not drawn natively in this change).
6. X11 and GNOME: unchanged (GTK3 overlay).
7. Windows and macOS: unchanged; they only see the renamed first button in the Linux renderer row of the shared panel.

## Pictures

- no picture: the change must look identical to today; the reference pictures are the goldens rendered from the current JS in phase 1 (`rust/cat-engine/tests/golden/`), and `docs/multi-cats.gif` shows today's look.

## Numbers

- Today: ~85% of one core, whole app, 8 cats, size 160%, 3840x2160, 60 fps, renderer OpenGL, sound off, Hyprland + RTX 4070 SUPER (repo `README.md:38-60`).
- Target, whole native helper at that scenario: <= 25% of one core (provisional, set by the plan, C4.6).
- Target, native helper vs WebKit helper tree, same scenario: <= 25% (provisional).
- Per-cat budgets, release build: draw p95 <= 0.35 ms, step p95 <= 0.05 ms, compose+blit p95 <= 0.1 ms (provisional, derived from the 25% target at 8 cats x 60 fps).
- JS today per cat: about 1.5 ms per frame (provisional, reviewer estimate in `plans/native-linux-renderer/REVIEW.md`; phase 1 measures it).
- Shared-memory buffer at 3840x2160: 33 MB each, 2-3 buffers (arithmetic).
- Visual tolerance: <= 0.5% of pixels with a channel delta > 24, alpha IoU >= 0.98 (contract C4.1).
- Estimate: 23 h AI wall-clock critical path, 38 h row sum, plus the phase-7 human gate (plan README).

## Research

- Code evidence and the logic inventory: `plans/native-linux-renderer/README.md` ("What the code actually is", "Logic inventory").
- Options compared (full Rust port, embedded JS, GPU raster, tune WebKit): README "Approach options"; crate versions from the crates.io API (2026-12-31): tiny-skia 0.12.0, smithay-client-toolkit 0.21.1, rodio 0.23.0, rquickjs 0.15.0, wgpu 31.0.1, gltf 1.4.1, bevy_vrm 0.5.0, bevy_vrm1 0.11.1.
- tiny-skia 0.12 supports the two-point conical gradient with a start radius that `rig.js:993` needs (`src/shaders/radial_gradient.rs:120-128` of the crate source).
- Reuse: the helper protocol (`rust/src/overlay.rs:20-30,196-233`), layer-surface setup, input region and stall watchdog (`rust/overlay-gtk4/src/overlay.rs:58-102,186-225`), renderer picker and restart path (`rust/src/config.rs:42-49`, `rust/src/main.rs:515-531`).
- Prior review: `plans/native-linux-renderer/REVIEW.md` (rev 1 rejected, B1-B6); rev 2 changes listed in README "Changes in rev 2".

## Not included

- The control panel stays a WebKit page (one idle web process remains for the panel).
- No native VRM (MToon, spring bones); VRM keeps the WebKit overlay.
- No change on Windows, macOS, X11 or GNOME beyond the shared button label.
- No fractional buffer scale: integer scale only, so at 1.5x the compositor scales the image (slightly softer).
- The JS engine stays (Windows, macOS, VRM, fallback); there is no automatic sync between the two implementations, only a CI warning when www/ changes.
- No GPU renderer unless the phase-2 budget fails and the user picks it.

## Acceptance list

1. With renderer "Native" on Hyprland or Sway, no `WebKitWebProcess` runs under the overlay helper (phase 5 check).
2. Every render golden (22 coats x key poses at px 1, 2, 3.2, outline/shadow on and off, yarn, ripple) matches within contract C4.1; the toast matches the real-WebKit capture in its shown state.
3. Seeded behaviour traces match the JS (C4.4): same transitions and audio frames, positions within 0.5 px.
4. Per-cat draw p95 <= 0.35 ms and step p95 <= 0.05 ms in the release build, or the lane stops and reports.
5. A frozen-clock capture of the native overlay in headless Sway matches the JS golden (no R/B swap, right scale and place).
6. Clicks pass through the overlay except on yarn balls; the yarn takes the click.
7. Killing the native helper brings the cats back with the WebKit overlay, with the reason in the log.
8. Headless README scenario: native helper <= 25% of one core and <= 25% of the WebKit helper tree.
9. Real Hyprland session, README scenario (phase 7, with the user's OK): whole app <= 25% of one core, and the native helper <= 25% of the WebKit helper tree.
10. `linux-tests.yml` runs the contract, render, behaviour and host unit tests on every PR.
11. The native binary links no `libwebkit*` or `libgtk*` (`ldd`).
12. Windows and macOS builds still pass and behave as before.

## Open questions

- D-U1 panel: keep the WebKit panel (suggested), or make it lazy (~1 h) or native (~6-8 h).
- D-U2 VRM: keep WebKit for VRM (suggested), or plan a native VRM follow-up.
- D-U3 default: native as the new Default (suggested), or keep WebKit as Default with Native as a choice.
- If the phase-2 per-cat budget misses: optimise the distance field (suggested first) or switch to a GPU raster.
