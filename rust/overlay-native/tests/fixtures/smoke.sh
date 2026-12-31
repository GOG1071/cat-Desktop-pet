#!/usr/bin/env bash
# Runs INSIDE the private headless Sway (two outputs: HEADLESS-1 1920x1080 at 0,0 and HEADLESS-2 1280x720 at 1920,0).
# Needs CATPET_BIN, CATPET_CLICK_BIN, CATPET_FIXTURES. Uses the stub engine (one orange 100x100 square, centred): the
# engine stubs of phase 1 panic until phases 2-3 land.
set -u
work=$(mktemp -d "$CATPET_SWAY_ROOT/smoke.XXXXXX")
pids=()
cleanup() { for p in "${pids[@]}"; do kill "$p" 2>/dev/null; done; exec 3>&- 2>/dev/null; }
trap cleanup EXIT
fail() { echo "SMOKE FAIL: $*" >&2; echo "--- host stdout"; cat "$work/out" 2>/dev/null; echo "--- host stderr"; cat "$work/err" 2>/dev/null; exit 1; }
ok() { echo "  ok: $*"; }

# R G B of one output pixel
px() { grim -g "$1,$2 1x1" -t ppm - | tail -c3 | od -An -tu1 | tr -s ' ' | sed 's/^ //'; }
wait_for() { local n=$1; shift; for _ in $(seq 1 $((n * 10))); do "$@" && return 0; sleep 0.1; done; return 1; }
has_ready() { grep -q '"t":"ready"' "$1"; }
# the extents are the whole layout (3200x1080: both outputs), not one output
click() { CATPET_CLICK="$1" "$CATPET_CLICK_BIN" --exact virtual_click >/dev/null 2>&1 || fail "virtual click client failed"; sleep 0.4; }
probe_size() { stat -c %s "$work/probe" 2>/dev/null || echo 0; }

start_host() { # $1 = name; stdin from fifo $work/$1.in on fd 3
  mkfifo "$work/$1.in"
  CATPET_TEST_STUB_ENGINE=1 "$CATPET_BIN" --data-dir "$work" < "$work/$1.in" > "$work/out" 2> "$work/err" &
  HOST=$!; pids+=("$HOST")
  exec 3> "$work/$1.in"
}
send() { echo "$1" >&3; }

echo "== no r: maps by itself after 2 s"
start_host a
sleep 1
has_ready "$work/out" && fail "ready before the first r and before the 2 s timeout"
wait_for 5 has_ready "$work/out" || fail "no ready 5 s after start without r"
grep -q 'no r within 2 s' "$work/out" || fail "the timeout path did not log why"
ok "waited for r, then mapped on the compositor's output and printed ready"
send q; wait $HOST; [ $? = 0 ] || fail "q did not exit 0"
exec 3>&-

echo "== probe window below the overlay"
export PROBE_OUT="$work/probe"; : > "$PROBE_OUT"
foot -e bash "$CATPET_FIXTURES/click-probe.sh" 2>/dev/null &
pids+=("$!")
wait_for 8 bash -c 'swaymsg -t get_tree | grep -q "\"app_id\": \"foot\""' || fail "probe window did not appear"
wait_for 8 test -e "$PROBE_OUT.ready" || fail "probe did not enable mouse reporting"
sleep 0.5
base=$(probe_size)

echo "== maps after r, ready, drawn colours"
start_host b
sleep 0.8
has_ready "$work/out" && fail "ready printed before r"
send "r 0 0 1920 1080"
wait_for 5 has_ready "$work/out" || fail "no ready after r"
sleep 0.5
[ "$(px 960 540)" = "255 128 0" ] || fail "centre pixel is '$(px 960 540)', want 255 128 0 (R/B swapped or alpha wrong?)"
ok "ready printed once; orange (255,128,0) reads orange on screen, so channel order is right"
[ "$(grep -c '"t":"ready"' "$work/out")" = 1 ] || fail "ready printed more than once"

echo "== click-through and the yarn region"
click 300,300,3200,1080
[ "$(probe_size)" -gt "$base" ] || fail "a click outside the yarn did not reach the window below"
ok "click outside yarn reaches the probe below"
base=$(probe_size)
send "y 300 300 40"; sleep 0.4
click 300,300,3200,1080
[ "$(probe_size)" = "$base" ] || fail "a click on the yarn circle leaked through to the window below (probe $base -> $(probe_size) bytes: $(cat -v "$work/probe" | tail -c 60))"
ok "y with one circle takes the click"
send "y -"; sleep 0.4
click 300,300,3200,1080
[ "$(probe_size)" -gt "$base" ] || fail "after y - the click did not pass through again"
ok "y - makes the surface click-through again"

echo "== visible"
send "v 0"; sleep 0.6
[ "$(px 960 540)" != "255 128 0" ] || fail "v 0 left the square on screen"
send "v 1"; sleep 1
[ "$(px 960 540)" = "255 128 0" ] || fail "v 1 did not bring the square back: $(px 960 540)"
ok "v 0 hides, v 1 shows again"

echo "== second output"
send "r 1920 0 1280 720"; sleep 1.2
[ "$(px 2560 360)" = "255 128 0" ] || fail "no square at the centre of HEADLESS-2: $(px 2560 360)"
[ "$(px 960 540)" != "255 128 0" ] || fail "the surface is still on HEADLESS-1"
ok "r moves the surface to the output with that geometry (square at 2560,360)"
send "r 0 0 1920 1080"; sleep 1.2
[ "$(px 960 540)" = "255 128 0" ] || fail "moving back to HEADLESS-1 failed"
ok "and back"

echo "== quit"
send q; wait $HOST; rc=$?
[ $rc = 0 ] || fail "q exited $rc"
exec 3>&-
ok "q exits 0"
start_host c; send "r 0 0 1920 1080"; wait_for 5 has_ready "$work/out" || fail "no ready (EOF run)"
exec 3>&-; wait $HOST; [ $? = 0 ] || fail "EOF did not exit 0"
ok "EOF on stdin exits 0"

echo "== exit codes"
WAYLAND_DISPLAY=catpet-no-such-socket "$CATPET_BIN" < /dev/null > "$work/o11" 2>&1; rc=$?
[ $rc = 11 ] || fail "missing Wayland socket exited $rc, want 11 (output: $(cat "$work/o11"))"
grep -q '"t":"log"' "$work/o11" || fail "exit 11 without a log line"
ok "WAYLAND_DISPLAY at a missing socket exits 11 with a log line first"
CATPET_TEST_EXIT=12 "$CATPET_BIN" < /dev/null > "$work/o12" 2>&1; [ $? = 12 ] || fail "CATPET_TEST_EXIT=12 did not exit 12"
ok "CATPET_TEST_EXIT"
echo "SMOKE OK"
