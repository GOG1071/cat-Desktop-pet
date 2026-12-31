# Phase 1 result: the engine on a real phone

Measured 2026-12-31 with `bash android/ci/bench-on-device.sh` (raw lines: `1-bench.json`). Bench:
`android/native/examples/phone_bench.rs`, release, `opt-level 3`, LTO, one unpinned thread, 40 rounds per draw case
(1 cat = 40 samples, 4 cats = 160), 600 `World::step` frames per step case.

## Device

GenPlay Pixel 4 XL (`google-pixel-4-xl-03b20f`), Android 15 (API 35), arm64-v8a, SoC Qualcomm SM8150 (Snapdragon 855:
1 x 2.84 GHz prime, 3 x 2.42 GHz gold, 4 x 1.78 GHz little; `cpuinfo_max_freq` read from cpu7/cpu0). One lease, released
the same session. A 2019 flagship: a conservative stand-in for a current mid-range phone, not for a 2024+ flagship.

## Numbers (ms per call, p50 / p95)

`draw_item` per cat, outline + shadow + fx on, 8 desktop poses and coats; "cats" = how many distinct cats the case cycles
(each call is one cat, so p95 is per cat). px = cat scale x buffer scale (the desktop bench's px, dpr 1).

| px | 1 cat | 4 cats |
|---|---|---|
| 1.0 | 4.74 / 5.13 | 5.00 / 5.61 |
| 1.5 | 6.20 / **6.26** | 6.32 / 7.19 |
| 2.0 | 7.93 / 7.99 | 8.03 / 9.02 |
| 2.75 | 11.61 / 11.69 | 11.62 / 12.83 |
| 3.5 | 27.16 / 27.78 | 29.00 / 32.10 |

`World::step` per frame (1080x2400 px at density 2.75, Android defaults scale 0.5, roam, 30 fps):

| cats | items per frame | p50 | p95 |
|---|---|---|---|
| 1 | 2 (cat + yarn) | 0.004 | 0.012 |
| 4 | 8 | 0.020 | 0.032 |

Step is negligible; everything is `draw_item`. About 4.7 ms of the cost is already there at px 1.0, so most of it is the
fixed per-draw geometry (distance field and trace), not raster; the desktop GPU spike reaches the same reading (0.82 ms
per cat of CPU geometry on a desktop P-core, `plans/native-linux-renderer/spike-gpu.md`). Against the desktop P-core
(p95 2.98-3.44 ms at px 1.6-2) the phone is about 2.3x at px 2 (7.99 vs at most 3.44 ms) and about 2.6x at the top px (27.8 ms at px 3.5 vs 10.7 ms at px 3.2).

## Emulator (pipeline proof only, never the decision basis)

Local AVD `Pixel_API36_arm` (x86_64 image, Android 16, API 36, swiftshader), 10 rounds and 200 steps, run on the build
host's CPU: all 12 cases printed, p95 3.3-8.8 ms at px 1.0-2.75 and 19-20 ms at px 3.5 (noisy, few samples). It proves
the x86_64 build, push and run path and the case check; nothing else.

## Kill criterion

Main cat at px 1.5: p95 **6.26 ms** on the phone (limit 10 ms). **Not tripped.** The CPU tiny-skia path stays.

## D2 values

D2 rule: `renderScaleCap` = largest px in {2.0, 1.5} whose p95 for the main cat plus `World::step` is at most
`frameBudgetMs / 2` = 5 ms. No candidate qualifies: px 2.0 gives 7.99 + 0.01 ms and px 1.5 gives 6.26 + 0.01 ms (even
px 1.0 is 5.13 ms). Values set in `contract.md` A8, flagged for the Owner:

- `renderScaleCap` = **1.5** (the lowest candidate; the rule found none within half the budget).
- `maxExtraCats` = **0**: after the main cat at px 1.5 (6.27 ms) 3.73 ms of the 10 ms are left, less than one more cat
  (6.32 ms p95 at 4 cats). One cat fits `frameBudgetMs` 10; two do not.

Reading of px for phase 2 to confirm: px in the bench is cat scale x buffer scale. At the Android default `scale 0.5` and
density 2.75 the uncapped px is 1.375, below the cap, so the cap only binds when the user raises the size (scale 1.0 at
density 2.75 would be px 2.75, 11.7 ms). If A4 means `renderScaleCap` as the buffer scale alone, 1.5 buffer scale at cat
scale 0.5 is px 0.75, cheaper than anything measured here.

## What this does not show

- One phone, one run per case, unpinned thread; a phone core at a different governor, thermal state or a 2024+ SoC will
  differ. GenPlay phones are streamed remotely; CPU behaviour is assumed native.
- Cost per displayed frame in a running app: the bench draws every call from scratch, the app skips frames when nothing
  changed (A5), so battery is not derived from these numbers.
- Real window sizes (the damage box of a cat, not the margin), `ANativeWindow` lock/post cost, JNI cost, compositing.
- px 3.2 on the phone (the desktop's third px); 3.5 is shown instead.
- Emulator numbers above are 10 rounds, not a measurement.
- The vello GPU path on a phone GPU; the spike is desktop NVIDIA only.
