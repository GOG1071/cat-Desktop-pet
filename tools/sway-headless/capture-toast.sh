#!/usr/bin/env bash
# Toast golden (contract C4.2): the REAL WebKit page in the existing GTK4 helper, headless Sway, `toast` action, captured
# with grim once the pill is fully shown (1.0 s; CSS fade is 0.22 s). Writes toast_shown.png, toast_bg.png (same crop
# before the toast, so the translucent pill can be rebuilt over the same background) and toast.json (sha256, crop,
# background colour, fc-match of the font stack) into the output dir.
#
#   capture-toast.sh [--out DIR] [--binary-dir DIR] [--text TEXT]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
out="$repo/rust/cat-engine/tests/golden/toast"
bdir=/home/gog1071/Projects/cat-Desktop-pet/rust/target/release
text="Renderer: Native"
while [ $# -gt 0 ]; do
  case "$1" in --out) out=$2;; --binary-dir) bdir=$2;; --text) text=$2;; *) echo "unknown flag $1" >&2; exit 2;; esac; shift 2
done
[ -x "$bdir/CatCursorPetOverlay" ] || { echo "no $bdir/CatCursorPetOverlay (build overlay-gtk4)" >&2; exit 2; }
mkdir -p "$out"
export CATPET_TOAST_OUT=$(cd "$out" && pwd) CATPET_TOAST_BIN="$bdir/CatCursorPetOverlay" CATPET_TOAST_TEXT=$text
exec "$here/run.sh" --output 1920x1080 -- bash -c '
set -eu
d="$XDG_DATA_HOME/CatCursorPet"; mkdir -p "$d"
fifo="$CATPET_SWAY_ROOT/in.fifo"; mkfifo "$fifo"
exec 3<>"$fifo"
GSK_RENDERER=${GSK_RENDERER:-gl} "$CATPET_TOAST_BIN" --data-dir "$d" <&3 >"$CATPET_SWAY_ROOT/helper.out" 2>"$CATPET_SWAY_ROOT/helper.err" &
helper=$!
trap "echo q >&3; sleep 0.3; kill $helper 2>/dev/null || true" EXIT
for _ in $(seq 1 150); do grep -q "\"ready\"" "$CATPET_SWAY_ROOT/helper.out" 2>/dev/null && break; kill -0 $helper 2>/dev/null || { cat "$CATPET_SWAY_ROOT/helper.err" >&2; echo "helper died" >&2; exit 1; }; sleep 0.2; done
grep -q "\"ready\"" "$CATPET_SWAY_ROOT/helper.out" || { echo "page never said ready" >&2; exit 1; }
echo "r 0 0 1920 1080" >&3
echo "f b:0,0,1920,1080" >&3
echo "c {\"silent\":true,\"config\":{\"coat\":\"siamese\",\"scale\":0.85,\"sound\":false,\"yarnEnabled\":false,\"mode\":\"sleep\",\"maxFps\":30,\"extraCats\":[]}}" >&3
sleep 2
geom="780,976 360x100"
grim -g "$geom" "$CATPET_TOAST_OUT/toast_bg.png"
python3 - "$CATPET_TOAST_TEXT" >"$CATPET_SWAY_ROOT/toast_action.txt" <<"PY"
import json, sys
print("a " + json.dumps({"action": "toast", "payload": {"text": sys.argv[1]}}))
PY
cat "$CATPET_SWAY_ROOT/toast_action.txt" >&3
sleep 1.0
grim -g "$geom" "$CATPET_TOAST_OUT/toast_shown.png"
python3 - "$CATPET_TOAST_OUT" "$CATPET_TOAST_TEXT" "$geom" <<"PY"
import hashlib, json, subprocess, sys
out, text, geom = sys.argv[1:4]
sha = lambda p: hashlib.sha256(open(f"{out}/{p}", "rb").read()).hexdigest()
fc = lambda q: subprocess.run(["fc-match", q], capture_output=True, text=True).stdout.strip()
xy, wh = geom.split(" ")
x, y = xy.split(",")
w, h = wh.split("x")
json.dump({"version": 1, "what": "toast pill fully shown, real WebKit (GTK4 helper, GskGLRenderer) in headless Sway, grim",
           "text": text, "output": [1920, 1080, 1], "crop": {"x": int(x), "y": int(y), "w": int(w), "h": int(h)},
           "background": "#000000", "background_note": "sway bg needs swaybg, which is not installed here, so the headless output stays black (measured: toast_bg.png is all srgb(0,0,0))", "css": "font 600 13px/1.3 \"Segoe UI\", system-ui, sans-serif; padding 8px 16px; radius 999px; bottom 36px; fade 0.22s ease",
           "fc_match_system_ui": fc("system-ui"), "fc_match_sans_serif": fc("sans-serif"), "fc_match_segoe_ui": fc("Segoe UI"),
           "files": {"toast_shown.png": sha("toast_shown.png"), "toast_bg.png": sha("toast_bg.png")}},
          open(f"{out}/toast.json", "w"), indent=1)
open(f"{out}/toast.json", "a").write("\n")
PY
echo "capture-toast: wrote $CATPET_TOAST_OUT/{toast_shown.png,toast_bg.png,toast.json}"
'
