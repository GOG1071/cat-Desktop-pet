#!/usr/bin/env bash
# Runs INSIDE a private headless Sway (started by measure.sh through run.sh). Mode in $1: visual | multi | fallback.
# Env from measure.sh: CATPET_BIN, CATPET_BIN_DIR, MEASURE_OUT, MANIFEST, GOLDEN1, GOLDEN8, HERE, CATPET_CLICK_BIN (multi).
# Appends `name<TAB>PASS|FAIL<TAB>detail` lines to $MEASURE_OUT/checks.tsv.
set -u
mode=${1:-}
work=$(mktemp -d "$CATPET_SWAY_ROOT/measure.XXXXXX")
pids=()
cleanup() { exec 3>&- 2>/dev/null; [ -s "$work/err" ] && cp "$work/err" "$MEASURE_OUT/native-$mode.err"; [ -s "$work/out" ] && cp "$work/out" "$MEASURE_OUT/native-$mode.out"; for p in "${pids[@]}"; do kill "$p" 2>/dev/null; done; }
trap cleanup EXIT
check() { printf '%s\t%s\t%s\n' "$1" "$2" "$3" >> "$MEASURE_OUT/checks.tsv"; echo "[$2] $1: $3"; }
wait_for() { local n=$1; shift; for _ in $(seq 1 $((n * 10))); do "$@" && return 0; sleep 0.1; done; return 1; }
has_ready() { grep -q '"t":"ready"' "$1"; }
send() { echo "$1" >&3; }

# start_native <entry file of the manifest>: frozen clock + replay of that golden's recorded inputs
start_native() {
  rm -f "$work/in"; mkfifo "$work/in"
  CATPET_TEST_CLOCK=6000:1 CATPET_TEST_REPLAY="$MANIFEST#frame/$1" \
    "$CATPET_BIN" --data-dir "$work" < "$work/in" > "$work/out" 2> "$work/err" &
  HOST=$!; pids+=("$HOST")
  exec 3> "$work/in"
}
stop_native() { send q; wait "$HOST" 2>/dev/null; exec 3>&-; }
note_path() { grep -ho "GPU renderer (vello on wgpu): [^\"]*\|using the CPU renderer[^\"]*" "$work/out" | sort -u >> "$MEASURE_OUT/visual-path.log"; }
# capture <name> <grim region>: the region of the headless output, saved next to the results
capture() { grim -g "$2" "$MEASURE_OUT/capture-$1.png"; }
# compare <name> <golden> <region>: capture, then the C4.1 comparison; returns its exit code
compare() {
  local res rc
  capture "$1" "$3" || { check "$1" FAIL "grim failed"; return 1; }
  res=$(python3 "$HERE/frame_compare.py" "$2" "$MEASURE_OUT/capture-$1.png"); rc=$?
  check "$1" "$([ $rc = 0 ] && echo PASS || echo FAIL)" "$res"
  return $rc
}
# blank <name> <region>: nothing is drawn there (every channel 0 on the black headless background)
blank() {
  local max; capture "$1" "$3" 2>/dev/null; max=$(magick "$MEASURE_OUT/capture-$1.png" -format '%[fx:maxima]' info:)
  check "$2" "$([ "$max" = 0 ] && echo PASS || echo FAIL)" "max channel $max (0 = blank)"
}

case "$mode" in
visual)
  start_native cats1_follow_seed1_t5000.png; send "r 0 0 1920 1080"
  wait_for 20 has_ready "$work/out" || check "visual: 1 cat, frozen frame" FAIL "no ready: $(tail -c 300 "$work/out")"
  sleep 1.5; note_path
  compare "visual-1cat" "$GOLDEN1" "0,0 1920x1080"
  # negative control: the same 1-cat capture against the 8-cat golden must be OUTSIDE the tolerance, else the comparer is blind
  python3 "$HERE/frame_compare.py" "$GOLDEN8" "$MEASURE_OUT/capture-visual-1cat.png" >/dev/null
  [ $? = 1 ] && check "visual: control (1-cat capture vs 8-cat golden fails)" PASS "comparer rejects a wrong frame" \
             || check "visual: control (1-cat capture vs 8-cat golden fails)" FAIL "comparer accepted a wrong frame"
  stop_native
  start_native cats8_roam_seed1_t5000.png; send "r 0 0 1920 1080"
  wait_for 20 has_ready "$work/out" || check "visual: 8 cats, frozen frame" FAIL "no ready: $(tail -c 300 "$work/out")"
  sleep 1.5; note_path
  compare "visual-8cats" "$GOLDEN8" "0,0 1920x1080"
  stop_native
  ;;
multi)
  # HEADLESS-1 3840x2160 at 0,0 and HEADLESS-2 1920x1080 at 3840,0
  start_native cats8_roam_seed1_t5000.png; send "r 3840 0 1920 1080"
  wait_for 20 has_ready "$work/out" || check "multi: ready on output 2" FAIL "no ready: $(tail -c 300 "$work/out")"
  sleep 1.5; note_path
  compare "multi-out2" "$GOLDEN8" "3840,0 1920x1080"
  blank "multi-out1-empty" "multi: output 1 is empty while the surface is on output 2" "0,0 3840x2160"
  send "r 0 0 3840 2160"; sleep 2
  compare "multi-hop-to-out1" "$GOLDEN8" "0,0 1920x1080"
  blank "multi-out2-empty" "multi: output 2 is empty after the hop to output 1" "3840,0 1920x1080"
  send "r 3840 0 1920 1080"; sleep 2
  compare "multi-hop-back" "$GOLDEN8" "3840,0 1920x1080"
  # input region follows: a probe window on output 2 under the overlay, virtual clicks at output-2 (300,300)
  export PROBE_OUT="$work/probe"; : > "$PROBE_OUT"
  foot -e bash "$HERE/../../rust/overlay-native/tests/fixtures/click-probe.sh" 2>/dev/null & pids+=("$!")
  wait_for 8 test -e "$PROBE_OUT.ready" || check "multi: click probe" FAIL "probe window did not start"
  swaymsg -q '[app_id="foot"] move container to output HEADLESS-2'; sleep 1.5
  swaymsg -t get_tree | python3 -c 'import sys,json
def w(n,o=""):
    if n.get("type")=="output": o=n["name"]
    if n.get("app_id"): print("window",n["app_id"],"on",o,n["rect"])
    for c in n.get("nodes",[])+n.get("floating_nodes",[]): w(c,o)
w(json.load(sys.stdin))' > "$MEASURE_OUT/multi-tree.txt"
  probe_size() { stat -c %s "$PROBE_OUT" 2>/dev/null || echo 0; }
  click() { CATPET_CLICK="4140,300,5760,2160" "$CATPET_CLICK_BIN" --exact virtual_click >/dev/null 2>&1; sleep 0.5; }
  click   # warm-up: the first click only moves focus to the probe window
  base=$(probe_size); click
  [ "$(probe_size)" -gt "$base" ] && check "multi: click on output 2 passes through (no yarn region)" PASS "probe $base -> $(probe_size) bytes" \
                                  || check "multi: click on output 2 passes through (no yarn region)" FAIL "probe stayed at $base bytes"
  base=$(probe_size); send "y 300 300 40"; sleep 0.5; click
  [ "$(probe_size)" = "$base" ] && check "multi: yarn circle on output 2 takes the click" PASS "probe stayed at $base bytes" \
                                || check "multi: yarn circle on output 2 takes the click" FAIL "probe $base -> $(probe_size) bytes"
  send "y -"; sleep 0.5; click
  [ "$(probe_size)" -gt "$base" ] && check "multi: y - makes output 2 click-through again" PASS "probe -> $(probe_size) bytes" \
                                  || check "multi: y - makes output 2 click-through again" FAIL "probe stayed at $base bytes"
  stop_native
  ;;
fallback)
  d="$XDG_DATA_HOME/CatCursorPet"; mkdir -p "$d"; log="$d/runtime_rust.log"
  echo '{"renderer":"","sound":false,"mode":"roam","maxFps":30}' > "$d/settings.json"
  CATPET_TEST_EXIT=10 "$CATPET_BIN_DIR/CatCursorPet" > "$work/app.log" 2>&1 & app=$!; pids+=("$app")
  fell() { grep -q "falling back to" "$log" 2>/dev/null; }
  ready_n() { local n; n=$(grep -c "PET READY" "$log" 2>/dev/null); echo "${n:-0}"; }
  ready1() { [ "$(ready_n)" -ge 1 ]; }
  child_named() { local p; for p in $(pgrep -P "$app"); do [ "$(basename "$(readlink /proc/$p/exe 2>/dev/null)")" = "$1" ] && return 0; done; return 1; }
  if wait_for 40 fell; then
    reason=$(grep -m1 "falling back to" "$log")
    case "$reason" in *"code 10"*|*"exit 10"*|*" 10"*) check "fallback: log names the reason (exit 10)" PASS "$reason";;
                      *) check "fallback: log names the reason (exit 10)" FAIL "$reason";; esac
  else
    check "fallback: log names the reason (exit 10)" FAIL "no 'falling back' line in the log; $(tail -3 "$log" 2>/dev/null)"
  fi
  if wait_for 40 ready1 && child_named CatCursorPetOverlay; then
    check "fallback: the WebKit helper starts and is ready" PASS "CatCursorPetOverlay is a child of the app; PET READY logged"
  else
    check "fallback: the WebKit helper starts and is ready" FAIL "no ready WebKit helper; $(tail -3 "$log" 2>/dev/null)"
  fi
  kill "$app" 2>/dev/null; wait "$app" 2>/dev/null
  ;;
*) echo "usage: measure-inner.sh visual|multi|fallback" >&2; exit 2 ;;
esac
exit 0
