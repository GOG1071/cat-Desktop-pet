# Phase 1 baseline: CPU per process of the WebKit app

Measured with `tools/sway-headless/cpu.sh` (utime+stime from `/proc/<pid>/stat`, 60 s window after a 15 s warm-up, n=3 runs,
whole process tree of the app, grouped by executable). Numbers are percent of ONE core, so 100 = one core fully busy.

- Machine: Intel i5-14600KF (20 threads). Binary: source build of this repo at `bc8260a`
  (`/home/gog1071/Projects/cat-Desktop-pet/rust/target/release/{CatCursorPet,CatCursorPetOverlay}`, built 2026-12-31 15:37, opt-level z), WebKitGTK helper with `GSK_RENDERER=gl`.
- Headless Sway (`tools/sway-headless/run.sh`, private runtime dir, `WLR_BACKENDS=headless`), output HEADLESS-1 at 3840x2160 scale 1, no input devices.
- Settings written to the private `XDG_DATA_HOME`: sound off, mode roam, size 160% on every cat, `maxFps` as stated, yarn on, outline and shadow on, renderer `gl`.
  Extra cats are the first N-1 of kitsune, mochi, calico, ragdoll, galaxy, tabby, tuxedo; the main cat is siamese.
- The software GL / compositor cost of headless Sway itself is not in these numbers (only the app's tree is sampled).
  `WebKitWebProcess` has 2 instances (the app page and a second web process); `bwrap` / `xdg-dbus-proxy` are the WebKit sandbox helpers.
- Raw JSON lines: `plans/native-linux-renderer/baseline-raw.jsonl`.

## (a) README scenario, headless: 8 cats, size 160%, 3840x2160, 60 fps, roam, sound off
#### a: README scenario (8 cats, size 160%, 3840x2160, 60 fps cap, roam, sound off, renderer gl)

| process (summed over its instances) | mean % of one core | runs |
|---|---|---|
| CatCursorPet | 0.17 | 0.17 / 0.18 / 0.17 |
| CatCursorPetOverlay | 5.64 | 5.78 / 5.55 / 5.60 |
| WebKitNetworkProcess | 0.00 | 0.00 / 0.00 / 0.00 |
| WebKitWebProcess | 74.78 | 74.10 / 74.32 / 75.92 |
| bwrap | 0.00 | 0.00 / 0.00 / 0.00 |
| xdg-dbus-proxy | 0.00 | 0.00 / 0.00 / 0.00 |
| TOTAL | 80.60 | 80.05 / 80.05 / 81.69 |

## (b) maxFps 30 and 60, 1 and 4 cats (size 160%, 3840x2160)
#### b: cats=1 fps cap=30 (size 160%, 3840x2160, renderer gl)

| process (summed over its instances) | mean % of one core | runs |
|---|---|---|
| CatCursorPet | 0.03 | 0.02 / 0.03 / 0.03 |
| CatCursorPetOverlay | 3.30 | 3.18 / 3.28 / 3.43 |
| WebKitNetworkProcess | 0.00 | 0.00 / 0.00 / 0.00 |
| WebKitWebProcess | 15.19 | 15.08 / 14.95 / 15.53 |
| bwrap | 0.00 | 0.00 / 0.00 / 0.00 |
| xdg-dbus-proxy | 0.00 | 0.00 / 0.00 / 0.00 |
| TOTAL | 18.51 | 18.28 / 18.26 / 19.00 |
#### b: cats=4 fps cap=30 (size 160%, 3840x2160, renderer gl)

| process (summed over its instances) | mean % of one core | runs |
|---|---|---|
| CatCursorPet | 0.05 | 0.08 / 0.08 / 0.00 |
| CatCursorPetOverlay | 3.52 | 3.77 / 3.55 / 3.23 |
| WebKitNetworkProcess | 0.01 | 0.00 / 0.02 / 0.00 |
| WebKitWebProcess | 32.76 | 34.44 / 33.39 / 30.46 |
| bwrap | 0.00 | 0.00 / 0.00 / 0.00 |
| xdg-dbus-proxy | 0.00 | 0.00 / 0.00 / 0.00 |
| TOTAL | 36.34 | 38.29 / 37.04 / 33.69 |
#### b: cats=1 fps cap=60 (size 160%, 3840x2160, renderer gl)

| process (summed over its instances) | mean % of one core | runs |
|---|---|---|
| CatCursorPet | 0.04 | 0.05 / 0.07 / 0.00 |
| CatCursorPetOverlay | 5.26 | 4.97 / 5.23 / 5.57 |
| WebKitNetworkProcess | 0.00 | 0.00 / 0.00 / 0.00 |
| WebKitWebProcess | 28.36 | 28.66 / 28.56 / 27.85 |
| bwrap | 0.00 | 0.00 / 0.00 / 0.00 |
| xdg-dbus-proxy | 0.00 | 0.00 / 0.00 / 0.00 |
| TOTAL | 33.65 | 33.68 / 33.86 / 33.41 |

#### b: cats=4 fps cap=60 (size 160%, 3840x2160, renderer gl)

| process (summed over its instances) | mean % of one core | runs |
|---|---|---|
| CatCursorPet | 0.11 | 0.07 / 0.13 / 0.12 |
| CatCursorPetOverlay | 5.44 | 5.35 / 5.47 / 5.50 |
| WebKitNetworkProcess | 0.01 | 0.00 / 0.02 / 0.02 |
| WebKitWebProcess | 66.81 | 55.82 / 72.60 / 72.02 |
| bwrap | 0.00 | 0.00 / 0.00 / 0.00 |
| xdg-dbus-proxy | 0.00 | 0.00 / 0.00 / 0.00 |
| TOTAL | 72.36 | 61.23 / 78.21 / 77.65 |

## (c) the user's own running app (read-only sample)

No sample was possible: no `CatCursorPet` process of this user was running at any point of phase 1 (`pgrep -x CatCursorPet` empty, checked
again immediately before this commit). The user's session was not touched to create one: no start, no restart, no config change.
The installed package is `cat-cursor-pet 2.1.1-1` (`/usr/bin/CatCursorPet`); the numbers above are from the source build at `bc8260a`, not the package.

To take it later, with the app running as normal: `tools/sway-headless/cpu.sh live` (reads `/proc` only, records the binary path, `settings.json`
and `hyprctl monitors`). For comparison, the configuration it would sample (read from `~/.local/share/CatCursorPet/settings.json`, read-only):
8 cats (siamese + 7 roam), size 85%, `maxFps` 60, renderer `gl`, follow mode, sound off; monitors DP-1 5120x2160@120 scale 1, DP-2 3840x2160@160 scale 1.
That is scenario (a) at a smaller size and with a different monitor set, so (a) is an upper-bound proxy, not a measurement of it.
