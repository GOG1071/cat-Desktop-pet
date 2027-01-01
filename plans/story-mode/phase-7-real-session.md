# Phase 7: Play check on the real Linux desktop (serial, human gate)

Lane: serial
Depends-on: 6
Gate: human
Status: BLOCKED
AI wall-clock: 0.5 h
Creates: `tools/real-session/story-play-check.sh`, `plans/story-mode/results-play.md`
Accept: `bash tools/real-session/story-play-check.sh`
AX: n/a because the script is a local test check only

## Goal

One look at the real thing before the PR is marked ready: pickups, recoloured cats and the panel are judged by eye
once (tests do not pin their look, D10).

Human step: the user OKs a ~10-minute run of the app on the live screen. `story-play-check.sh` copies the user's
`settings.json` and `story.json` aside and restores them on exit (trap), starts the app with `--story-speed 20`
(phase 6 flag: pickups, drains and breeding checks 20x faster, pity starts at 9, no saves), walks the user through the
steps below, asks y/n after each, writes the answers to `plans/story-mode/results-play.md`, and exits non-zero on any
"n", on an app exit, or on the engine's `cat-engine: unknown coat` stderr line (`render/coat.rs:183`).

## Steps and checks

1. Switch to Story; onboard Calico/Black male and Kitsune/Orange Tabby female; confirm.
   Check: step 1 answer "y" in `results-play.md` (both cats drawn with the picked looks).
2. Click a falling coin and a gem.
   Check: step 2 answer "y" (counters rise by the shown amounts).
3. Wait for a cat to catch a pickup.
   Check: step 3 answer "y" (a cat runs and pounces, the counter rises).
4. Feed and water a cat; put a cat to sleep with the mode button, then press Wake.
   Check: step 4 answer "y" (bars rise, cash falls by the price, the cat wakes).
5. Wait for the kitten toast.
   Check: step 5 answer "y" (a third, smaller cat appears and is listed as a kitten).
6. Reset data, then switch to Sandbox.
   Check: step 6 answer "y" (onboarding shows again; Sandbox cats are as before).

Defects go back to the owning lane as fix tasks.
