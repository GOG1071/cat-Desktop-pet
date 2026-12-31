#!/usr/bin/env bash
# Runs INSIDE a private headless Sway (tools/sway-headless/run.sh, one output 1920x1080). Needs CATPET_BIN (the REAL engine, not
# the stub) and CATPET_CLICK_BIN. Regression test: a click on the yarn circle must reach the engine, so the ball is thrown.
#
# The main app (rust/src/input_hook.rs, evdev) withholds a press that lands on a yarn ball and expects the overlay to deliver
# it; the web page did (www/pet-app.js via the shim of rust/src/assets.rs), the native host had no wl_pointer and dropped it.
# Observable: the engine's `{"t":"yarn",...}` line on stdout (the ball hitbox) moves once the ball is hit.
set -u
work=$(mktemp -d "$CATPET_SWAY_ROOT/yarn-click.XXXXXX")
pids=()
cleanup() { for p in "${pids[@]}"; do kill "$p" 2>/dev/null; done; exec 3>&- 2>/dev/null; }
trap cleanup EXIT
fail() { echo "YARN-CLICK FAIL: $*" >&2; echo "--- host stdout (tail)"; tail -n 12 "$work/out" 2>/dev/null; echo "--- host stderr"; cat "$work/err" 2>/dev/null; exit 1; }
ok() { echo "  ok: $*"; }
wait_for() { local n=$1; shift; for _ in $(seq 1 $((n * 10))); do "$@" && return 0; sleep 0.1; done; return 1; }
has_ready() { grep -q '"t":"ready"' "$work/out"; }
send() { echo "$1" >&3; }
yarn_lines() { grep -c '"t":"yarn"' "$work/out"; }
# "x y r" of the first ball in the last yarn message
last_ball() { grep '"t":"yarn"' "$work/out" | tail -1 | python3 -c 'import sys,json; b=json.loads(sys.stdin.read())["balls"][0]; print(*[int(v) for v in b])'; }
click() { CATPET_CLICK_SETTLE_MS=500 CATPET_CLICK="$1,1920,1080" "$CATPET_CLICK_BIN" --exact virtual_click >/dev/null 2>&1 || fail "virtual click client failed"; }

mkfifo "$work/in"
CATPET_RENDERER=cpu "$CATPET_BIN" --data-dir "$work" < "$work/in" > "$work/out" 2> "$work/err" &
pids+=("$!")
exec 3> "$work/in"
# Sleeping cats do not chase or bump the ball, so it stays where it came to rest.
send 'c {"silent":true,"config":{"mode":"sleep","sound":false,"yarnEnabled":true,"maxFps":30,"extraCats":[]}}'
send "r 0 0 1920 1080"
send "f b:0,0,1920,1080"
wait_for 10 has_ready || fail "no ready"

# the ball settles after it is placed; wait for 1.5 s with no new hitbox message
prev=-1
for _ in $(seq 1 100); do
  n=$(yarn_lines)
  [ "$n" = "$prev" ] && break
  prev=$n; sleep 1.5
done
[ "$(yarn_lines)" -gt 0 ] || fail "the engine never sent a yarn hitbox"
read -r bx by br <<< "$(last_ball)"
echo "  ball at $bx,$by r=$br"
settled=$(yarn_lines)
sleep 2
[ "$(yarn_lines)" = "$settled" ] || fail "control: the ball moved without a click"
ok "control: the ball rests for 2 s without a click"

# what the main app does on every yarn message: the circle becomes the input region
send "y $bx $by $br"; sleep 0.6
click "$bx,$by"
sleep 2
[ "$(yarn_lines)" -gt "$settled" ] || fail "a click on the yarn circle (input region) did not reach the engine: the ball did not move"
read -r nx ny nr <<< "$(last_ball)"
ok "a click on the yarn circle throws the ball: $bx,$by -> $nx,$ny"
echo "YARN-CLICK OK"
