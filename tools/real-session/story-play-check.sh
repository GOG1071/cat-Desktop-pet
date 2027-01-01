#!/usr/bin/env bash
# Phase 7 (story-mode): one look at Story on the live desktop (~10 min). Starts the release build with `--story-speed 20`
# (pickups, drains and breeding checks 20x faster, pity starts at 9, no saves), walks you through 6 steps, asks y/n after
# each and writes the answers to plans/story-mode/results-play.md.
# Exits non-zero on any "n", when the app exits, or on the `cat-engine: unknown coat` stderr line.
#
# IT RUNS ON THE USER'S LIVE SCREEN. It refuses to start while CatCursorPet is running (quit the pet first; it never kills
# it). settings.json and story.json are copied aside and restored on exit (trap), also on error or Ctrl-C.
#
#   bash tools/real-session/story-play-check.sh      Env: SPC_RESULTS (output path)
set -u
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
results=${SPC_RESULTS:-$repo/plans/story-mode/results-play.md}
target=${CARGO_TARGET_DIR:-$repo/rust/target}; bin="$target/release"
data="${XDG_DATA_HOME:-$HOME/.local/share}/CatCursorPet"
out=$(mktemp -d "${TMPDIR:-/tmp}/catpet-story.XXXXXX")
log="$out/app.log"
app=""
fail() { echo "STORY-PLAY FAIL: $*" >&2; exit 1; }

# ---- preflight (comm names are cut at 15 characters, so pgrep -x needs the cut name)
for n in CatCursorPet CatCursorPetNative CatCursorPetOverlay; do
  [ -z "$(pgrep -x "${n:0:15}")" ] || fail "$n is running. Quit the pet first (tray menu); this script never kills it."
done
for b in CatCursorPet CatCursorPetNative; do
  [ -x "$bin/$b" ] || fail "no $bin/$b (build: cd rust && cargo build --release -j 10 -p cat_cursor_pet -p overlay-native)"
done
mkdir -p "$data" "$(dirname "$results")"

# ---- save the user's files, restore on any exit
had_settings=0; had_story=0
[ -f "$data/settings.json" ] && { cp -p "$data/settings.json" "$out/settings.json" && had_settings=1; }
[ -f "$data/story.json" ] && { cp -p "$data/story.json" "$out/story.json" && had_story=1; }
cleanup() {
  [ -n "$app" ] && kill "$app" 2>/dev/null && wait "$app" 2>/dev/null
  pkill -P $$ 2>/dev/null
  if [ "$had_settings" = 1 ]; then cp -p "$out/settings.json" "$data/settings.json"; else rm -f "$data/settings.json"; fi
  if [ "$had_story" = 1 ]; then cp -p "$out/story.json" "$data/story.json"; else rm -f "$data/story.json"; fi
  echo "restored settings.json and story.json (log: $log)"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# ---- start the app (the helper CatCursorPetNative is found next to the exe)
"$bin/CatCursorPet" --story-speed 20 > "$out/stdout.log" 2> "$log" < /dev/null &
app=$!
sleep 3
kill -0 "$app" 2>/dev/null || fail "the app exited at start: $(tail -n 5 "$log")"

check_app() {
  kill -0 "$app" 2>/dev/null || fail "the app exited while running: $(tail -n 5 "$log")"
  ! grep -q 'cat-engine: unknown coat' "$log" || fail "stderr has 'cat-engine: unknown coat' (render/coat.rs)"
}

steps=(
  "Switch to Story in the panel; onboard Calico/Black male and Kitsune/Orange Tabby female; confirm. Are both cats drawn with the picked looks?"
  "Click a falling coin and a gem. Do the counters rise by the shown amounts?"
  "Wait for a cat to catch a pickup. Does it run and pounce, and does the counter rise?"
  "Feed and water a cat; put a cat to sleep with the mode button, then press Wake. Do the bars rise, cash fall by the price, and the cat wake?"
  "Wait for the kitten toast. Does a third, smaller cat appear and get listed as a kitten?"
  "Reset data, then switch to Sandbox. Does onboarding show again, and are the Sandbox cats as before?"
)
{
  echo "# Story play check (phase 7)"
  echo
  echo "Run: $(date -Is), binary: $bin/CatCursorPet, flag: --story-speed 20"
  echo
} > "$results"

bad=0
for i in "${!steps[@]}"; do
  n=$((i + 1))
  echo; echo "Step $n/6: ${steps[$i]}"
  ans=""
  while :; do
    check_app
    read -r -t 1 -p "  [y/n] " ans && [ -n "$ans" ] && case "$ans" in y|Y|n|N) break ;; esac
  done
  case "$ans" in y|Y) a=y ;; *) a=n; bad=1 ;; esac
  echo "- step $n: $a - ${steps[$i]}" >> "$results"
  [ "$a" = n ] && { echo "" >> "$results"; echo "Result: FAIL at step $n" >> "$results"; fail "step $n answered n (see $results)"; }
done
check_app
echo "" >> "$results"; echo "Result: PASS (6/6)" >> "$results"
echo "STORY-PLAY PASS: results in $results"
exit $bad
