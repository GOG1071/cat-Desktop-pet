# Phase 6: Headless measurement and end-to-end checks (serial)

Lane: serial
Depends-on: 5
AI wall-clock: 2 h
Creates: `tools/sway-headless/measure.sh`, `plans/native-linux-renderer/results.md`
Accept: `bash tools/sway-headless/measure.sh`
Tree node: `tree/0-root.md` (root, before the PR)

## Goal

`measure.sh` exits non-zero when ANY target below is missed, and writes `results.md` (raw numbers both sides, per
process, n and run length).

1. CPU, headless, same matrix and attribution as `baseline.md`: native helper <= 25% of the WebKit helper tree at every
   point, and native helper <= 25% of one core at the README scenario (8 cats, 3840x2160, size 160%, 60 fps).
2. Visual, frozen time (B5): the native binary honours `CATPET_TEST_CLOCK=<ms>:<seed>` (test seam, contract C1). Pose
   source: the native run replays the same scripted inputs as the phase-1 harness and freezes at seed 1, t = 5 s; the
   reference is the phase-1 whole-frame golden for that seed, time and cat count (1 and 8 cats). Captured with `grim` in
   headless Sway and compared with the C4.1 rule. Fails on: swapped R/B, wrong buffer scale, wrong placement or output,
   premultiplied-alpha errors (halo or dark fringe), missing parts, a behaviour drift that moved a cat. The live WebKit
   capture is not pixel-compared (its clock cannot be frozen without editing www/).
3. Multi-monitor: two headless outputs (3840x2160 and 1920x1080); `r` hops the surface; frozen-clock crop on each
   output matches; the input region follows (virtual click).
4. Fallback: native forced to exit 10 via `CATPET_TEST_EXIT=10`; the WebKit helper starts and the log names the reason.

Known gap (N7): integer buffer scale; at fractional output scales the compositor resamples, so the native cat is
slightly softer than WebKit there. Not measured here: the real Hyprland session (phase 7).
