#!/usr/bin/env bash
# Runs INSIDE a private headless Sway (tools/sway-headless/run.sh, one output 1920x1080). Needs CATPET_BIN (the REAL engine) and
# CATPET_CLICK_BIN. Phase 6 of plans/story-mode: with Story on and yarn OFF, a click on a falling coin must reach the engine
# exactly once as `{"t":"pickup",...,"by":"user"}` (drained from StepOut.story_out to stdout, read by main), and must not poke the
# main cat (Follow mode); a click beside the coin must do nothing.
# Same setup as yarn-click.sh: its own data dir, stdin fifo, the helper's stdout in a file.
set -u
work=$(mktemp -d "$CATPET_SWAY_ROOT/pickup-click.XXXXXX")
pids=()
cleanup() { for p in "${pids[@]}"; do kill "$p" 2>/dev/null; done; exec 3>&- 2>/dev/null; }
trap cleanup EXIT
fail() { echo "PICKUP-CLICK FAIL: $*" >&2; echo "--- host stdout (tail)"; tail -n 14 "$work/out" 2>/dev/null; echo "--- host stderr"; cat "$work/err" 2>/dev/null; exit 1; }
ok() { echo "  ok: $*"; }
wait_for() { local n=$1; shift; for _ in $(seq 1 $((n * 10))); do "$@" && return 0; sleep 0.1; done; return 1; }
has_ready() { grep -q '"t":"ready"' "$work/out"; }
send() { echo "$1" >&3; }
count() { grep -c "$1" "$work/out"; }
# lines of the host stdout that are {"t":"pickup","id":<id>,...}, any key order ("by" filters a caught-by value when given)
pickup_lines() { python3 -c 'import sys,json
id_,by=int(sys.argv[1]),(sys.argv[2] if len(sys.argv)>2 else None)
n=0
for l in open(sys.argv[3]):
    try: m=json.loads(l)
    except Exception: continue
    if m.get("t")=="pickup" and m.get("id")==id_ and (by is None or m.get("by")==by): n+=1
print(n)' "$1" "${2:-}" "$work/out"; }
click() { CATPET_CLICK_SETTLE_MS=500 CATPET_CLICK="$1,1920,1080" "$CATPET_CLICK_BIN" --exact virtual_click >/dev/null 2>&1 || fail "virtual click client failed"; }
# "x y r" of the first pickup in the last yarn message, empty when that message lists none
last_pickup() {
  grep '"t":"yarn"' "$work/out" | tail -1 | python3 -c 'import sys,json
for l in sys.stdin:
    p=json.loads(l).get("pickups") or []
    if p: print(*[int(v) for v in p[0]])'
}
# the pickup has landed when two samples 0.7 s apart agree
landed() {
  local a b
  a=$(last_pickup); [ -n "$a" ] || return 1
  sleep 0.7
  b=$(last_pickup); [ "$a" = "$b" ]
}

mkfifo "$work/in"
CATPET_RENDERER=cpu "$CATPET_BIN" --data-dir "$work" < "$work/in" > "$work/out" 2> "$work/err" &
pids+=("$!")
exec 3> "$work/in"
# Story on, yarn OFF, the main cat follows the cursor: the pickup must be clickable on its own.
send 'c {"silent":true,"config":{"story":true,"mode":"follow","sound":false,"yarnEnabled":false,"maxFps":30,"extraCats":[]}}'
send "r 0 0 1920 1080"
send "f b:0,0,1920,1080"
wait_for 10 has_ready || fail "no ready"
grep -q '"caps":\["story"\]' "$work/out" || fail "the ready line carries no story cap"
ok "ready with caps [story]"

# 1. a pickup nobody is sent for: only the user can take it
send 'a {"action":"storyItem","payload":{"id":1,"kind":"cash","x":0.5,"catcher":null}}'
wait_for 15 landed || fail "the pickup never showed up in a yarn message"
read -r px py pr <<< "$(last_pickup)"
echo "  pickup at $px,$py r=$pr"
# what the main app does on every yarn message: the circles become the input region
send "y $px $py $pr"; sleep 0.6
click "$px,$py"
sleep 1.5
n=$(python3 -c 'import sys,json
n=0
for l in open(sys.argv[1]):
    try: m=json.loads(l)
    except Exception: continue
    if m.get("t")=="pickup" and m.get("id")==1 and m.get("ev")=="caught" and m.get("by")=="user": n+=1
print(n)' "$work/out")
[ "$n" = 1 ] || { n2=$(count '"t":"pickup"'); fail "expected exactly one caught-by-user line for id 1, got $n (pickup lines: $n2)"; }
ok "one {pickup, caught, by user} line reached stdout"
[ "$(count '"kind":"poke"')" = 0 ] || fail "the click also poked the main cat"
ok "no poke act line (the cat was not pressed through the pickup)"

# 2. a click beside a second pickup does nothing
send 'a {"action":"storyItem","payload":{"id":2,"kind":"gem","x":0.3,"catcher":null}}'
wait_for 15 landed || fail "the second pickup never showed up"
read -r qx qy qr <<< "$(last_pickup)"
send "y $qx $qy $qr"; sleep 0.6
click "$((qx + qr + 120)),$qy"
sleep 1.5
[ "$(pickup_lines 2)" = 0 ] || fail "a click beside the pickup produced an event for id 2"
ok "a click beside the pickup yields no caught"
echo "PICKUP-CLICK OK"
