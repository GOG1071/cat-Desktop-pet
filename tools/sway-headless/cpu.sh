#!/usr/bin/env bash
# CPU per process of the cat app, from /proc/<pid>/stat (utime+stime), over a fixed window, n runs.
#
#   cpu.sh run  [--cats N] [--scale PCT] [--fps N] [--output WxH] [--secs S] [--runs N] [--warm S]
#               [--renderer KEY] [--mode follow|roam] [--binary-dir DIR] [--label TEXT]
#       Starts the real app (CatCursorPet + its overlay helper, or CatCursorPetNative once it exists) in a private
#       headless Sway with the given settings and samples the whole process tree. The cats roam (mode roam, sound off).
#   cpu.sh live [--secs S] [--runs N]
#       Read-only sample of the already running CatCursorPet of this user (no restart, no config change). Records its
#       settings.json and `hyprctl monitors` scale/size next to the numbers.
#
# Output: one markdown table per scenario on stdout (per process group: cpu% of one core, mean of the runs and each run),
# and the raw JSON lines in $CATPET_CPU_RAW if set. $CATPET_CPU_PATHLOG, if set, collects the renderer-path log lines
# of each run (GPU adapter, CPU fallback). Needs python3.
set -u
here=$(cd "$(dirname "$0")" && pwd)
cmd=${1:-}; shift || true

sample_py() {
cat <<'PY'
import os, sys, time, json, collections
# argv: root_pid secs warm label
root = int(sys.argv[1]); secs = float(sys.argv[2]); warm = float(sys.argv[3]); label = sys.argv[4]
hz = os.sysconf('SC_CLK_TCK')
def table():
    out = {}
    for d in os.listdir('/proc'):
        if not d.isdigit(): continue
        try:
            s = open(f'/proc/{d}/stat').read()
            rest = s[s.rindex(')') + 2:].split()
            comm = s[s.index('(') + 1:s.rindex(')')]
            out[int(d)] = (int(rest[1]), comm, int(rest[11]) + int(rest[12]))
        except Exception:
            pass
    return out
def tree(t, root):
    kids = collections.defaultdict(list)
    for pid, (ppid, _, _) in t.items(): kids[ppid].append(pid)
    seen, st = [], [root]
    while st:
        p = st.pop()
        if p in t and p not in seen:
            seen.append(p); st.extend(kids[p])
    return seen
def group(t, pid):
    comm = t[pid][1]
    try:
        cmd = open(f'/proc/{pid}/cmdline').read().split('\0')
        exe = os.path.basename(cmd[0]) if cmd and cmd[0] else comm
    except Exception:
        exe = comm
    return exe or comm
time.sleep(warm)
t0 = table(); w0 = time.time()
time.sleep(secs)
t1 = table(); w1 = time.time()
res = collections.defaultdict(lambda: [0, 0])
for pid in tree(t1, root):
    g = group(t1, pid)
    a = t0.get(pid, (0, '', None))[2]
    if a is None: a = 0
    res[g][0] += t1[pid][2] - a
    res[g][1] += 1
wall = w1 - w0
rows = {g: {'cpu_pct': round(v[0] / hz / wall * 100, 2), 'procs': v[1]} for g, v in res.items()}
print(json.dumps({'label': label, 'secs': round(wall, 2), 'groups': rows,
                  'total_pct': round(sum(v[0] for v in res.values()) / hz / wall * 100, 2)}))
PY
}

summarise() { # stdin: JSON lines of one scenario
python3 -c "$(cat <<'PY'
import sys, json, collections
rows = [json.loads(l) for l in open(sys.argv[1]) if l.startswith('{')]
if not rows: print('(no samples)'); sys.exit(1)
groups = sorted({g for r in rows for g in r['groups']})
print(f"| process (summed over its instances) | mean % of one core | runs |")
print("|---|---|---|")
for g in groups + ['TOTAL']:
    vals = [r['total_pct'] if g == 'TOTAL' else r['groups'].get(g, {}).get('cpu_pct', 0.0) for r in rows]
    print(f"| {g} | {sum(vals)/len(vals):.2f} | {' / '.join(f'{v:.2f}' for v in vals)} |")
PY
)" "$1"
}

case "$cmd" in
  run)
    cats=8; scale=160; fps=60; output=3840x2160; secs=60; runs=3; warm=15; renderer=gl; mode=roam
    bdir=/home/gog1071/Projects/cat-Desktop-pet/rust/target/release; label=
    while [ $# -gt 0 ]; do
      case "$1" in
        --cats) cats=$2;; --scale) scale=$2;; --fps) fps=$2;; --output) output=$2;; --secs) secs=$2;; --runs) runs=$2;;
        --warm) warm=$2;; --renderer) renderer=$2;; --mode) mode=$2;; --binary-dir) bdir=$2;; --label) label=$2;;
        *) echo "unknown flag $1" >&2; exit 2;;
      esac; shift 2
    done
    [ -n "$label" ] || label="cats=$cats size=${scale}% fps=$fps output=$output renderer=${renderer:-default}"
    [ -x "$bdir/CatCursorPet" ] || { echo "no $bdir/CatCursorPet" >&2; exit 2; }
    for i in $(seq 1 "$runs"); do
      CATPET_CATS=$cats CATPET_SCALE=$scale CATPET_FPS=$fps CATPET_RENDERER=$renderer CATPET_MODE=$mode \
      CATPET_SECS=$secs CATPET_WARM=$warm CATPET_LABEL="$label" CATPET_BDIR=$bdir CATPET_SAMPLER="$(sample_py)" \
      "$here/run.sh" --output "$output" -- bash -c '
        set -u
        d="$XDG_DATA_HOME/CatCursorPet"; mkdir -p "$d"
        coats=(kitsune mochi calico ragdoll galaxy siamese tabby tuxedo)
        python3 - "$d/settings.json" "$CATPET_CATS" "$CATPET_SCALE" "$CATPET_FPS" "$CATPET_RENDERER" "$CATPET_MODE" <<"PY2"
import sys, json
path, cats, scale, fps, renderer, mode = sys.argv[1:7]
names = ["kitsune","mochi","calico","ragdoll","galaxy","tabby","tuxedo"]
main = "siamese"
s = {"coat": main, "scale": int(scale)/100.0, "sound": False, "mode": mode, "maxFps": int(fps), "renderer": renderer,
     "showOutline": True, "showShadow": True, "yarnEnabled": True,
     "extraCats": [{"coat": names[i], "mode": "roam", "scale": int(scale)/100.0} for i in range(int(cats)-1)]}
json.dump(s, open(path, "w"))
PY2
        "$CATPET_BDIR/CatCursorPet" >"$CATPET_SWAY_ROOT/app.log" 2>&1 &
        app=$!
        # wait for the overlay process to exist (the app builds it after its own startup)
        for _ in $(seq 1 100); do pgrep -P $app >/dev/null && break; sleep 0.2; done
        python3 -c "$CATPET_SAMPLER" $app "$CATPET_SECS" "$CATPET_WARM" "$CATPET_LABEL" >"$CATPET_SWAY_ROOT/sample.json" 2>"$CATPET_SWAY_ROOT/sample.err"
        rc=$?
        # which renderer path the helper took (GPU adapter or CPU fallback), for CATPET_CPU_PATHLOG
        [ -n "${CATPET_CPU_PATHLOG:-}" ] && grep -ho "GPU renderer (vello on wgpu): [^\"]*\|using the CPU renderer[^\"]*\|native helper ([A-Za-z]*) started\|falling back[^\"]*" "$d/runtime_rust.log" 2>/dev/null | sort -u >> "$CATPET_CPU_PATHLOG"
        kill $app 2>/dev/null; wait $app 2>/dev/null
        cat "$CATPET_SWAY_ROOT/sample.json"
        [ $rc -eq 0 ] || { cat "$CATPET_SWAY_ROOT/sample.err" >&2; tail -5 "$CATPET_SWAY_ROOT/app.log" >&2; }
        exit $rc
      ' | tee -a "${CATPET_CPU_RAW:-/dev/null}"
    done | { tmp=$(mktemp); cat >"$tmp"; echo "#### $label"; echo; summarise "$tmp"; rm -f "$tmp"; }
    ;;
  live)
    secs=60; runs=3
    while [ $# -gt 0 ]; do case "$1" in --secs) secs=$2;; --runs) runs=$2;; *) echo "unknown flag $1" >&2; exit 2;; esac; shift 2; done
    pid=$(pgrep -x -u "$(id -u)" CatCursorPet | head -1)
    [ -n "$pid" ] || { echo "no running CatCursorPet of this user" >&2; exit 1; }
    echo "#### live: running app pid $pid, binary $(readlink /proc/$pid/exe), no restart, no config change"
    echo; echo "settings.json (read only):"; echo '```json'
    cat "${XDG_DATA_HOME:-$HOME/.local/share}/CatCursorPet/settings.json" 2>/dev/null
    echo '```'
    echo "hyprctl monitors (name, size, scale):"; echo '```'
    hyprctl monitors -j 2>/dev/null | python3 -c "
import sys, json
for m in json.load(sys.stdin):
    print(m['name'], '%dx%d@%d' % (m['width'], m['height'], round(m['refreshRate'])), 'scale', m['scale'])
" 2>&1
    echo '```'; echo
    for i in $(seq 1 "$runs"); do python3 -c "$(sample_py)" "$pid" "$secs" 0 live; done | { tmp=$(mktemp); cat >"$tmp"; summarise "$tmp"; cat "$tmp" >> "${CATPET_CPU_RAW:-/dev/null}" 2>/dev/null; rm -f "$tmp"; }
    ;;
  *) sed -n 2,14p "$0"; exit 2;;
esac
