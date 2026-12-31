# Phase 7: Real-session A/B on this Hyprland + NVIDIA machine (serial, human gate)

Lane: serial
Depends-on: 6
Gate: human
Status: BLOCKED
AI wall-clock: 1 h
Creates: `tools/real-session/ab.sh`, `plans/native-linux-renderer/results-real.md`
Accept: `bash tools/real-session/ab.sh`
Tree node: `tree/0-root.md` (root, before the PR is marked ready)

## Goal

Measure the scenario the user complained about, on the real desktop (B3). Until this runs, "CPU fixed" is untested.

Human step: the user OKs a ~5-minute window where the app runs on their live screen with 8 cats (it shows on screen
and, if a screen recorder is running, in the recording). The script checks `pgrep gpu-screen-recorder` and stops with a
message if one is running, saves the user's `settings.json` and restores it at the end.

`ab.sh`: README scenario (8 cats, roam, size 160%, 60 fps, sound off, the 3840x2160 monitor), 60 s warm-up then 60 s
measured, n=3, per process as `baseline.md`: (A) renderer `gl` (WebKit helper, as in the README table), (B) renderer `""`
(native). Pass: B whole app <= 25% of one core and B helper <= 25% of A helper tree (provisional targets, C4.6).
Writes `results-real.md`; exits non-zero on a miss.
