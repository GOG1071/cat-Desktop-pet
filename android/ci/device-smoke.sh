#!/usr/bin/env bash
# Phase 5 Accept (plans/android-overlay-pet/phase-5-integration.md): the debug app on one device or emulator, one
# PASS or FAIL line per check (names carry the PACK acceptance numbers), exit 1 on any FAIL (AX-01).
#   bash android/ci/device-smoke.sh
# Env: ADB       the adb command (default `adb`; emulator: ADB="adb -s emulator-5554"; GenPlay: ADB="gphone adb <lease> <name> --").
#      APK       debug APK (default android/app/build/outputs/apk/debug/app-debug.apk; build it with android/ci/build-debug.sh).
#      SHOTS     directory for the screenshots (default android/ci/smoke-shots, untracked).
#      REPORT    CPU result file (default plans/android-overlay-pet/progress/5-device.md; a section is appended).
# Needs jq and python3 on the host. The device must be unlocked with no secure lock screen (the script sends keyevents).
set -uo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
ADB=${ADB:-adb}
APK=${APK:-$repo/android/app/build/outputs/apk/debug/app-debug.apk}
SHOTS=${SHOTS:-$repo/android/ci/smoke-shots}
REPORT=${REPORT:-$repo/plans/android-overlay-pet/progress/5-device.md}
TUNING=$repo/android/app/src/main/assets/tuning.json
PKG=com.catcursorpet.app
bad=0
die() { echo "device-smoke: FAIL: $*" >&2; exit 1; }
pass() { echo "PASS $1"; }
fail() { echo "FAIL $1 -- $2"; bad=1; }
check() { if [ "$2" = ok ]; then pass "$1"; else fail "$1" "$2"; fi; } # name, ok|reason
a() { $ADB "$@" | tr -d '\r'; }
for t in jq python3 awk; do command -v "$t" >/dev/null 2>&1 || die "$t is required on the host"; done
[ -f "$APK" ] || die "no APK at $APK (bash android/ci/build-debug.sh)"
[ -f "$TUNING" ] || die "no $TUNING"
mkdir -p "$SHOTS"

sdk=$(a shell getprop ro.build.version.sdk)
[ -n "$sdk" ] || die "device not reachable through: $ADB"
play_idle_ms=$(jq -er .playIdleMs "$TUNING") || die "tuning.json has no playIdleMs"
frame_budget_ms=$(jq -er .frameBudgetMs "$TUNING") || die "tuning.json has no frameBudgetMs"
size=$(a shell wm size | tail -1 | grep -o '[0-9]*x[0-9]*')
sw=${size%x*}; sh=${size#*x}
dpi=$(a shell wm density | tail -1 | grep -o '[0-9]*$')
density=$(awk -v d="$dpi" 'BEGIN{printf "%.4f", d/160}')
orig_rot=$(a shell settings get system accelerometer_rotation)
cleanup() {
  a shell settings put system user_rotation 0 >/dev/null
  a shell settings put system accelerometer_rotation "${orig_rot:-1}" >/dev/null
  a shell am force-stop $PKG >/dev/null
}
trap cleanup EXIT

# ---- helpers --------------------------------------------------------------------------------------------------------
log() { a logcat -d -s catpet:I; }
logclear() { a logcat -c >/dev/null; }
# wait_log <ere> <seconds>: 0 when a catpet line matching the pattern shows up in time
wait_log() { local i; for ((i = 0; i < $2 * 2; i++)); do log | grep -Eq "$1" && return 0; sleep 0.5; done; return 1; }
last_val() { log | grep -E "$1" | tail -1; }          # last matching catpet line
probe() { last_val 'catpet: probe ' | sed 's/.*catpet: probe //'; } # latest probe JSON
dump_ui() { a shell uiautomator dump /sdcard/catpet-ui.xml >/dev/null 2>&1; a shell cat /sdcard/catpet-ui.xml; }
# node_bounds <xml> <attr> <value>: "l t r b" of the first node whose attr equals value (case-insensitive)
node_bounds() {
  echo "$1" | grep -o '<node [^>]*>' | grep -iF "$2=\"$3\"" | head -1 |
    sed -n 's/.*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]".*/\1 \2 \3 \4/p'
}
tap_box() { local l t r b; read -r l t r b <<<"$1"; a shell input tap $(((l + r) / 2)) $(((t + b) / 2)); }
# tap_action <label>: expands the shade, taps the notification action with that label, collapses the shade
tap_action() {
  local xml box title try
  a shell cmd statusbar expand-notifications >/dev/null; sleep 1.5
  for try in 1 2 3; do
    xml=$(dump_ui); box=$(node_bounds "$xml" text "$1")
    [ -n "$box" ] && break
    title=$(node_bounds "$xml" text "Cats are out") # collapsed card: drag it open to show the actions
    [ -n "$title" ] || break
    read -r l t r b <<<"$title"
    a shell input swipe $(((l + r) / 2)) $((t + 20)) $(((l + r) / 2)) $((t + 400)) 300; sleep 1
  done
  [ -n "${box:-}" ] || { a shell cmd statusbar collapse >/dev/null; echo "no '$1' action in the shade" >&2; return 1; }
  tap_box "$box"; sleep 0.5
  a shell cmd statusbar collapse >/dev/null
}
# overlay_frames: "l t r b" per TYPE_APPLICATION_OVERLAY window of the app, from dumpsys window
overlay_frames() {
  a shell dumpsys window windows | awk -v pkg="$PKG" '
    function flush(   s) {
      if (blk ~ pkg && blk ~ /APPLICATION_OVERLAY|type=2038/ && match(blk, /[Ff]rame=\[-?[0-9]+,-?[0-9]+\]\[-?[0-9]+,-?[0-9]+\]/)) {
        s = substr(blk, RSTART, RLENGTH); gsub(/[A-Za-z=]/, "", s); gsub(/[][,]/, " ", s); print s
      }
      blk = ""
    }
    /^ *Window #[0-9]+ / { flush() } { blk = blk "\n" $0 } END { flush() }'
}
# shot <name>: raw RGBA screenshot in $SHOTS/<name>.raw plus a PNG for people
shot() {
  a shell screencap "/sdcard/catpet-$1.raw" >/dev/null && $ADB pull "/sdcard/catpet-$1.raw" "$SHOTS/$1.raw" >/dev/null 2>&1 || return 1
  a shell screencap -p "/sdcard/catpet-$1.png" >/dev/null && $ADB pull "/sdcard/catpet-$1.png" "$SHOTS/$1.png" >/dev/null 2>&1
}
# diff_px <rawA> <rawB> <l> <t> <r> <b>: pixels in the box whose colour differs
diff_px() {
  python3 -I - "$@" <<'PY'
import struct, sys
a, b, l, t, r, bm = sys.argv[1], sys.argv[2], *map(int, sys.argv[3:7])
def load(p):
    d = open(p, 'rb').read()
    w, h = struct.unpack('<II', d[:8])
    return w, h, d[len(d) - w * h * 4:]
wa, ha, pa = load(a); wb, hb, pb = load(b)
assert (wa, ha) == (wb, hb), "screenshot sizes differ"
l, t, r, bm = max(l, 0), max(t, 0), min(r, wa), min(bm, ha)
n = 0
for y in range(t, bm):
    ra, rb = pa[(y * wa + l) * 4:(y * wa + r) * 4], pb[(y * wa + l) * 4:(y * wa + r) * 4]
    if ra != rb:
        for x in range(0, len(ra), 4):
            if any(abs(ra[x + c] - rb[x + c]) > 24 for c in range(3)):
                n += 1
print(n)
PY
}

# ---- 1. install, permission off: the card and a disabled "Start cats" (acc. 1) --------------------------------------
a shell pm uninstall $PKG >/dev/null 2>&1
out=$($ADB install -r -t "$APK" 2>&1 | tr -d '\r' | tail -1)
case "$out" in *Success*) ;; *) die "install failed: $out" ;; esac
a shell appops set $PKG SYSTEM_ALERT_WINDOW deny >/dev/null
a shell input keyevent 224 >/dev/null; a shell wm dismiss-keyguard >/dev/null 2>&1
a shell am start -W -n $PKG/.ui.MainActivity >/dev/null; sleep 2
xml=$(dump_ui)
start_node=$(echo "$xml" | grep -o '<node [^>]*>' | grep -F 'resource-id="com.catcursorpet.app:id/start_button"' | head -1)
r=ok
echo "$xml" | grep -qi 'text="Let the cats walk over your apps"' || r="the card title is missing from the UI dump"
[ -n "$start_node" ] || r="no start_button node in the UI dump"
echo "$start_node" | grep -q 'enabled="false"' || r="Start cats is enabled with the overlay permission off"
check "acc1 permission card shown, Start cats disabled" "$r"
a shell am force-stop $PKG >/dev/null
a shell appops set $PKG SYSTEM_ALERT_WINDOW allow >/dev/null
[ "$sdk" -ge 33 ] && a shell pm grant $PKG android.permission.POST_NOTIFICATIONS >/dev/null 2>&1

# ---- 2. autostart: foreground service, windows, touch pass-through, notification (acc. 3, 4) -----------------------
logclear
a shell am start -W -n $PKG/.ui.MainActivity --es autostart 1 >/dev/null
if wait_log 'catpet: windows n=[2-9]' 20; then
  a shell input keyevent 3 >/dev/null; sleep 2 # home: the cats are over the launcher
  svc=$(a shell dumpsys activity services $PKG)
  r=ok
  echo "$svc" | grep -q 'isForeground=true' || r="the service is not in the foreground"
  echo "$svc" | grep -Eqi '0x40000000|specialUse' || r="the foreground service type is not specialUse"
  check "acc3 foreground service of type specialUse" "$r"
  n=$(last_val 'catpet: windows n=' | sed 's/.*windows n=//')
  [ "${n:-0}" -ge 2 ] && check "acc3 windows n=$n (cat + yarn)" ok || check "acc3 at least 2 windows" "windows n=${n:-none}"
  frames=$(overlay_frames)
  count=$(echo "$frames" | grep -c .)
  biggest=$(echo "$frames" | awk '{a=($3-$1)*($4-$2); if (a>m) m=a} END{print m+0}')
  half=$((sw * sh / 2))
  if [ "$count" -ge 2 ] && [ "$biggest" -lt "$half" ]; then check "acc4 $count overlay windows, largest $biggest px2 < half the screen ($half)" ok
  else check "acc4 no overlay window larger than half the screen" "windows=$count largest=$biggest half=$half"; fi
  notif=$(a shell dumpsys notification --noredact | awk -v pkg="$PKG" '/NotificationRecord\(/ {on = ($0 ~ pkg)} on')
  r=ok
  for act in Play Hide Stop; do echo "$notif" | grep -q "\"$act\"" || r="notification action '$act' missing"; done
  echo "$notif" | grep -q 'Cats are out' || r="notification title 'Cats are out' missing"
  check "acc3 notification shows Play, Hide, Stop" "$r"
else
  for c in "acc3 foreground service of type specialUse" "acc3 at least 2 windows" "acc4 touch pass-through window sizes" "acc3 notification shows Play, Hide, Stop"; do
    fail "$c" "the cats never started (no 'catpet: windows n>=2' line in 20 s; logcat: $(log | tail -2 | tr '\n' ' '))"
  done
fi
first_resize=$(last_val 'catpet: resize ' | sed 's/.*resize //')

# ---- 3. pixels of the cat (acc. 3) and Hide / Show (acc. 8) ---------------------------------------------------------
pj=$(probe)
if [ -n "$pj" ] && shot cats-on; then
  cx=$(jq -r '.[0].x' <<<"$pj"); cy=$(jq -r '.[0].y' <<<"$pj")
  gx=$(awk -v x="$cx" -v d="$density" 'BEGIN{printf "%d", x*d}'); gy=$(awk -v y="$cy" -v d="$density" 'BEGIN{printf "%d", y*d}')
  box=$(overlay_frames | awk -v x="$gx" -v y="$gy" '$1<=x && x<=$3 && $2<=y && y<=$4 {print; exit}')
  logclear
  tap_action Hide
  if wait_log 'catpet: windows n=0' 6; then check "acc8 Hide removes every window" ok; else check "acc8 Hide removes every window" "no 'windows n=0' line after tapping Hide"; fi
  sleep 1; shot cats-off
  logclear
  tap_action Show
  if wait_log 'catpet: windows n=[2-9]' 6; then check "acc8 Show brings the windows back" ok; else check "acc8 Show brings the windows back" "no 'windows n>=2' line after tapping Show"; fi
  if [ -n "$box" ]; then
    read -r l t r b <<<"$box"
    n=$(diff_px "$SHOTS/cats-on.raw" "$SHOTS/cats-off.raw" "$l" "$t" "$r" "$b")
    [ "${n:-0}" -ge 200 ] && check "acc3 cat pixels in its window ($n px differ from the Hide shot)" ok || check "acc3 cat pixels in its window" "only ${n:-?} px differ between cats-on and cats-off in [$box]; see $SHOTS"
  else check "acc3 cat pixels in its window" "no overlay window contains the cat's ground point ($gx,$gy)"; fi
else
  for c in "acc8 Hide removes every window" "acc8 Show brings the windows back" "acc3 cat pixels in its window"; do fail "$c" "no probe line or no screenshot"; done
fi
sleep 2

# ---- 4. tap on the cat, swipe from the yarn (acc. 5, 6) ------------------------------------------------------------
pj=$(probe)
if [ -n "$pj" ]; then
  before=$(jq -r '.[0].state' <<<"$pj")
  hx=$(jq -r '.[0].hotspot[0]' <<<"$pj"); hy=$(jq -r '.[0].hotspot[1]' <<<"$pj")
  tx=$(awk -v x="$hx" -v d="$density" 'BEGIN{printf "%d", x*d}'); ty=$(awk -v y="$hy" -v d="$density" 'BEGIN{printf "%d", y*d}')
  logclear; a shell input tap "$tx" "$ty"
  r=ok
  wait_log 'catpet: touch kind=DOWN target=CAT' 2 || r="no 'touch kind=DOWN target=CAT' line within 2 s of a tap at $tx,$ty"
  changed=0
  for _ in 1 2 3 4; do
    [ "$(jq -r '.[0].state' <<<"$(probe)")" != "$before" ] && changed=1 && break; sleep 0.5
  done
  [ "$r" = ok ] && [ "$changed" = 0 ] && r="the cat state stayed '$before' for 2 s after the tap"
  check "acc5 tap on the cat: touch line and state change" "$r"
  sleep 2; pj=$(probe)
  yx=$(jq -r '.[0].yarn[0]' <<<"$pj"); yy=$(jq -r '.[0].yarn[1]' <<<"$pj")
  sx=$(awk -v x="$yx" -v d="$density" 'BEGIN{printf "%d", x*d}'); sy=$(awk -v y="$yy" -v d="$density" 'BEGIN{printf "%d", y*d}')
  ex=$((sw * 3 / 10)); ey=$((sh / 2))
  logclear; a shell input swipe "$sx" "$sy" "$ex" "$ey" 700
  r="the yarn never came within $((sw / 7)) px of the swipe end ($ex,$ey)"
  for _ in 1 2 3 4 5; do
    sleep 0.5; yj=$(probe)
    px=$(jq -r '.[0].yarn[0]' <<<"$yj"); py=$(jq -r '.[0].yarn[1]' <<<"$yj")
    ok=$(awk -v x="$px" -v y="$py" -v d="$density" -v ex="$ex" -v ey="$ey" -v tol="$((sw / 7))" 'BEGIN{dx=x*d-ex; dy=y*d-ey; print (dx*dx+dy*dy <= tol*tol) ? 1 : 0}')
    [ "$ok" = 1 ] && r=ok && break
  done
  log | grep -q 'catpet: touch kind=DOWN target=YARN' || r="no 'touch kind=DOWN target=YARN' line for the swipe from the yarn at $sx,$sy"
  check "acc6 yarn follows the swipe end" "$r"
else
  fail "acc5 tap on the cat: touch line and state change" "no probe line"; fail "acc6 yarn follows the swipe end" "no probe line"
fi

# ---- 5. play mode (acc. 7) ------------------------------------------------------------------------------------------
logclear
tap_action Play
if wait_log 'catpet: mode play=1' 4; then
  big=$(overlay_frames | awk -v w="$sw" -v h="$sh" '($3-$1)*($4-$2) >= w*h*0.9 {n++} END{print n+0}')
  [ "$big" -ge 1 ] && r=ok || r="no full-screen window while play=1"
  wait_log 'catpet: mode play=0' $(((play_idle_ms + 1000 + 999) / 1000)) || r="play=0 did not follow within playIdleMs ($play_idle_ms) + 1 s"
  sleep 1
  big=$(overlay_frames | awk -v w="$sw" -v h="$sh" '($3-$1)*($4-$2) >= w*h*0.9 {n++} END{print n+0}')
  [ "$big" = 0 ] || r="a full-screen window is still there after play=0"
  check "acc7 Play: full-screen layer, ends after playIdleMs" "$r"
else
  fail "acc7 Play: full-screen layer, ends after playIdleMs" "no 'mode play=1' line after tapping Play"
fi

# ---- 6. screen off / on (acc. 9) -------------------------------------------------------------------------------------
a shell input keyevent 223 >/dev/null; sleep 2; logclear; sleep 3
off=$(log | grep -c 'catpet: frame n=')
[ "$off" = 0 ] && check "acc9 no frame line with the screen off" ok || check "acc9 no frame line with the screen off" "$off frame lines in 3 s of screen off"
a shell input keyevent 224 >/dev/null; sleep 1; a shell wm dismiss-keyguard >/dev/null 2>&1; a shell input keyevent 82 >/dev/null
if wait_log 'catpet: frame n=' 6; then check "acc9 frame lines resume after unlock" ok; else check "acc9 frame lines resume after unlock" "no frame line within 6 s of waking the screen"; fi

# ---- 7. rotation (acc. 10) -------------------------------------------------------------------------------------------
a shell settings put system accelerometer_rotation 0 >/dev/null
logclear; a shell settings put system user_rotation 1 >/dev/null
if wait_log 'catpet: resize w=' 5; then
  new=$(last_val 'catpet: resize ' | sed 's/.*resize //')
  w=$(sed -n 's/w=\([0-9]*\) h=.*/\1/p' <<<"$new"); h=$(sed -n 's/.*h=\([0-9]*\)/\1/p' <<<"$new")
  r=ok
  [ "$new" != "$first_resize" ] && [ "$w" -gt "$h" ] || r="resize line '$new' is not the swapped size of '$first_resize'"
  sleep 2.2
  if [ "$r" = ok ]; then
    outside=$(jq -r --argjson w "$w" --argjson h "$h" --argjson d "$density" '[.[] | select(.x*$d < 0 or .x*$d > $w or .y*$d < 0 or .y*$d > $h)] | length' <<<"$(probe)")
    [ "${outside:-1}" = 0 ] || r="${outside:-?} cat(s) outside the ${w}x${h} screen 2 s after the resize"
  fi
  check "acc10 rotation: resize with swapped size, cats inside" "$r"
else
  check "acc10 rotation: resize with swapped size, cats inside" "no 'catpet: resize' line within 5 s of rotating"
fi
a shell settings put system user_rotation 0 >/dev/null; sleep 2

# ---- 8. CPU of one roaming cat (acc. 13) -----------------------------------------------------------------------------
pid=$(a shell pidof $PKG | awk '{print $1}')
if [ -n "$pid" ]; then
  fps=30 # the governor may run slower than the 60 default; the budget is defined at 30 fps (contract A5/A8)
  top=$(a shell top -b -n 5 -d 2 -p "$pid")
  cpu=$(echo "$top" | awk -v pid="$pid" '
    /%CPU/ { for (i = 1; i <= NF; i++) if ($i ~ /%CPU/) col = i; next }
    col && $1 == pid { n++; if (n > 1) { s += $col; m++ } }  # the first sample is since process start
    END { if (m) printf "%.1f", s / m }')
  if [ -n "$cpu" ]; then
    ms=$(awk -v c="$cpu" -v f="$fps" 'BEGIN{printf "%.2f", c / 100 * 1000 / f}')
    verdict=$(awk -v m="$ms" -v b="$frame_budget_ms" 'BEGIN{print (m <= b) ? "PASS" : "FAIL"}')
    model=$(a shell getprop ro.product.model); abi=$(a shell getprop ro.product.cpu.abi)
    [ -f "$REPORT" ] || printf '# Phase 5 device results\n\nWritten by `android/ci/device-smoke.sh`; sections are appended per run.\n' > "$REPORT"
    printf '\n## CPU, %s (%s, Android %s), %s\n\n- one roaming cat, %s fps, `top -b -n 5 -d 2` mean of samples 2-5 of the app process: **%s %%** of one core = %s ms of CPU per frame\n- limit `frameBudgetMs` %s: **%s**\n' \
      "$model" "$abi" "$(a shell getprop ro.build.version.release)" "$(date -u +%F)" "$fps" "$cpu" "$ms" "$frame_budget_ms" "$verdict" >> "$REPORT"
    [ "$verdict" = PASS ] && check "acc13 CPU $cpu % = $ms ms/frame <= frameBudgetMs $frame_budget_ms (written to $REPORT)" ok || check "acc13 CPU within frameBudgetMs" "$cpu % = $ms ms per frame at $fps fps > $frame_budget_ms"
  else check "acc13 CPU within frameBudgetMs" "could not read a %CPU sample for pid $pid from top"; fi
else check "acc13 CPU within frameBudgetMs" "the app process is gone"; fi

# ---- Stop (acc. 8) ---------------------------------------------------------------------------------------------------
tap_action Stop
sleep 2
svc=$(a shell dumpsys activity services $PKG)
notif=$(a shell dumpsys notification --noredact | awk -v pkg="$PKG" '/NotificationRecord\(/ {on = ($0 ~ pkg)} on')
r=ok
echo "$svc" | grep -q 'ServiceRecord' && r="the service is still listed"
echo "$notif" | grep -q 'Cats are out' && r="the notification is still there"
check "acc8 Stop removes the service and the notification" "$r"

[ "$bad" = 0 ] && echo "device-smoke: all checks PASS (screenshots in $SHOTS)" || echo "device-smoke: at least one check FAILED" >&2
exit "$bad"
