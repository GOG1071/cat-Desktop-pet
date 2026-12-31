#!/usr/bin/env bash
# Phase 6: headless measurement and end-to-end checks of the native renderer. Exits non-zero when ANY pass condition is
# missed; writes plans/native-linux-renderer/results.md. Everything runs in private headless Sway sessions (run.sh), never
# the user's session.
#
#   bash tools/sway-headless/measure.sh [--skip-build] [--only cpu|visual|multi|fallback]...
#
# Pass conditions:
#   cpu       native whole app (CatCursorPet tree, TOTAL of cpu.sh) <= 40% of one core at the README scenario (8 cats,
#             3840x2160, size 160%, 60 fps, roam, sound off). The native/WebKit ratio is reported, not a condition.
#   visual    frozen clock (CATPET_TEST_CLOCK=6000:1 + CATPET_TEST_REPLAY) whole-frame capture equals the phase-1 frame
#             golden for 1 and 8 cats by the C4.1 rule (frame_compare.py), plus a negative control that must FAIL.
#   multi     two outputs (3840x2160, 1920x1080): `r` hops the surface, the frozen frame matches on each output, the
#             input region follows (virtual click through / blocked by a yarn circle on the second output).
#   fallback  CATPET_TEST_EXIT=10: the WebKit helper starts and the log names the reason.
# Env: MEASURE_RUNS (3), MEASURE_SECS (60), MEASURE_WARM (15), MEASURE_WEBKIT_MATRIX=1 (WebKit at every matrix point, not
# only the README point), MEASURE_OUT (work dir, default a temp dir), MEASURE_RESULTS (results.md path).
set -u
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
runs=${MEASURE_RUNS:-3}; secs=${MEASURE_SECS:-60}; warm=${MEASURE_WARM:-15}
results=${MEASURE_RESULTS:-$repo/plans/native-linux-renderer/results.md}
out=${MEASURE_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/catpet-measure.XXXXXX")}
mkdir -p "$out"
skip_build=0; only=()
while [ $# -gt 0 ]; do
  case "$1" in --skip-build) skip_build=1; shift;; --only) only+=("$2"); shift 2;; *) echo "unknown flag $1" >&2; exit 2;; esac
done
want() { [ ${#only[@]} -eq 0 ] && return 0; local s; for s in "${only[@]}"; do [ "$s" = "$1" ] && return 0; done; return 1; }
cargo_cmd() { if command -v mise >/dev/null 2>&1; then nice mise x rust@1.100.1 -- cargo "$@"; else nice cargo "$@"; fi; }
target=${CARGO_TARGET_DIR:-$repo/rust/target}; bin="$target/release"
manifest="$repo/rust/cat-engine/tests/golden/manifest.json"
golden1="$repo/rust/cat-engine/tests/golden/frame/cats1_follow_seed1_t5000.png"
golden8="$repo/rust/cat-engine/tests/golden/frame/cats8_roam_seed1_t5000.png"
checks="$out/checks.tsv"; : > "$checks"
check() { # name PASS|FAIL detail
  printf '%s\t%s\t%s\n' "$1" "$2" "$3" >> "$checks"; echo "[$2] $1: $3"
}

if [ $skip_build = 0 ]; then
  echo "== build (release, locked)"
  (cd "$repo/rust" && cargo_cmd build --release --locked 2>&1 | tail -2)
fi
for b in CatCursorPet CatCursorPetOverlay CatCursorPetNative; do [ -x "$bin/$b" ] || { echo "no $bin/$b" >&2; exit 2; }; done
export CATPET_BIN="$bin/CatCursorPetNative"

# ---------------------------------------------------------------- CPU
cpu_point() { # label renderer cats fps -> appends the table to $out/cpu.md and the raw lines to $out/cpu-raw.jsonl
  CATPET_CPU_RAW="$out/cpu-raw.jsonl" CATPET_CPU_PATHLOG="$out/renderer-path.log" \
    bash "$here/cpu.sh" run --cats "$3" --fps "$4" --scale 160 --output 3840x2160 --renderer "$2" \
    --secs "$secs" --warm "$warm" --runs "$runs" --binary-dir "$bin" --label "$1" | tee -a "$out/cpu.md"
}
if want cpu; then
  echo "== CPU, headless Sway 3840x2160, size 160%, n=$runs x ${secs}s after ${warm}s warm-up"
  : > "$out/cpu.md"; : > "$out/cpu-raw.jsonl"; : > "$out/renderer-path.log"
  cpu_point "webkit cats=8 fps=60 (renderer gl)" gl 8 60
  cpu_point "native cats=8 fps=60 (renderer default)" "" 8 60
  for pt in "1 30" "4 30" "1 60" "4 60"; do
    set -- $pt
    cpu_point "native cats=$1 fps=$2 (renderer default)" "" "$1" "$2"
    [ "${MEASURE_WEBKIT_MATRIX:-0}" = 1 ] && cpu_point "webkit cats=$1 fps=$2 (renderer gl)" gl "$1" "$2"
  done
  python3 - "$out/cpu-raw.jsonl" "$checks" <<'PY'
import json, sys, collections
rows = collections.defaultdict(list)
for l in open(sys.argv[1]):
    if l.startswith('{'):
        r = json.loads(l); rows[r['label']].append(r['total_pct'])
mean = lambda l: sum(l) / len(l)
nat = next((mean(v) for k, v in rows.items() if k.startswith('native cats=8 fps=60')), None)
web = next((mean(v) for k, v in rows.items() if k.startswith('webkit cats=8 fps=60')), None)
BAR = 40.0
nk = next((k for k in rows if k.startswith('native cats=8 fps=60')), None)
name = f"cpu: native whole app at the README scenario <= {BAR:.0f}% of one core"
if nat is None:
    line = f"{name}\tFAIL\tno samples"
else:
    detail = f"{nat:.2f}% (runs {', '.join(f'{x:.2f}' for x in rows[nk])})"
    if web:
        detail += f"; WebKit {web:.2f}%; native/WebKit = {nat / web:.1%} (information, not a condition)"
    line = f"{name}\t{'PASS' if nat <= BAR else 'FAIL'}\t{detail}"
open(sys.argv[2], 'a').write(line + "\n")
PY
  tail -1 "$checks"
fi

# ---------------------------------------------------------------- visual, multi-monitor, fallback
export MEASURE_OUT="$out" MANIFEST="$manifest" GOLDEN1="$golden1" GOLDEN8="$golden8" HERE="$here" CATPET_BIN_DIR="$bin"
: > "$out/visual-path.log"
if want visual; then
  echo "== visual: frozen clock, whole frame vs phase-1 golden (1 and 8 cats), 1920x1080"
  bash "$here/run.sh" --output 1920x1080 -- bash "$here/measure-inner.sh" visual || check "visual: run" FAIL "run.sh exited $?"
fi
if want multi; then
  echo "== multi-monitor: 3840x2160 + 1920x1080"
  click=$(cd "$repo/rust" && cargo_cmd test -p overlay-native --test fixtures --no-run --message-format=json 2>/dev/null |
    python3 -c 'import sys,json
for l in sys.stdin:
    try: m=json.loads(l)
    except Exception: continue
    if m.get("executable") and m.get("target",{}).get("name")=="fixtures": print(m["executable"])' | tail -1)
  if [ -x "$click" ]; then
    CATPET_CLICK_BIN="$click" bash "$here/run.sh" --output 3840x2160 --output 1920x1080 -- bash "$here/measure-inner.sh" multi || check "multi: run" FAIL "run.sh exited $?"
  else
    check "multi: run" FAIL "the virtual-click fixture client did not build"
  fi
fi
if want fallback; then
  echo "== fallback: native forced to exit 10"
  bash "$here/run.sh" --output 1920x1080 -- bash "$here/measure-inner.sh" fallback || check "fallback: run" FAIL "run.sh exited $?"
fi

# ---------------------------------------------------------------- results.md and the exit code
python3 - "$out" "$results" "$secs" "$runs" "$warm" <<'PY'
import sys, os, subprocess, datetime
out, results, secs, runs, warm = sys.argv[1:6]
rd = lambda n: open(os.path.join(out, n)).read() if os.path.exists(os.path.join(out, n)) else ""
rows = [l.rstrip("\n").split("\t") for l in rd("checks.tsv").splitlines() if l.strip()]
sh = lambda c: subprocess.run(c, shell=True, capture_output=True, text=True).stdout.strip()
paths = sorted(set(rd("renderer-path.log").splitlines()) | set(rd("visual-path.log").splitlines()))
L = ["# Phase 6 results: headless measurement of the native renderer", "",
     f"Generated by `bash tools/sway-headless/measure.sh` on {datetime.date.today()}. Source commit: `{sh('git rev-parse --short HEAD')}` (+ working tree).",
     f"CPU: `tools/sway-headless/cpu.sh` (utime+stime from /proc, whole process tree of the app, percent of ONE core), n={runs} runs of {secs} s after a {warm} s warm-up,",
     "headless Sway (`run.sh`), 3840x2160 scale 1, size 160%, roam, sound off, same attribution as `baseline.md`.",
     f"Machine: {sh('lscpu | grep -m1 \"Model name\" | sed \"s/.*: *//\"')}; GPU {sh('nvidia-smi --query-gpu=name,driver_version --format=csv,noheader')}.", "",
     "## Pass conditions", "", "| check | result | detail |", "|---|---|---|"]
L += [f"| {r[0]} | {r[1]} | {r[2] if len(r) > 2 else ''} |".replace("\n", " ") for r in rows]
L += ["", "## What the native path used in headless Sway", ""]
L += [f"- `{p}`" for p in paths] or ["- (no renderer line captured)"]
L += ["", "Headless Sway has no GPU of its own, but `WLR_BACKENDS=headless` only changes the compositor: the native helper's wgpu",
      "opens the machine's real Vulkan device and presents to the Wayland surface, so the headless numbers are the GPU path on the",
      "real NVIDIA card (not llvmpipe, not the CPU fallback) when the line above says `GPU renderer`. The WebKit side runs software",
      "GL here. Whether the native path would also work on a machine with no Vulkan device is not measured by this script.", "",
      "## CPU tables (percent of one core, mean of the runs)", ""]
L.append(rd("cpu.md") or "(cpu not run)")
L += ["", "Known gap (N7): integer buffer scale; at fractional output scales the compositor resamples, so the native cat is slightly",
      "softer than WebKit there. Not measured here: the real Hyprland session (phase 7, `results-real.md`).", ""]
open(results, "w").write("\n".join(L))
bad = [r for r in rows if r[1] != "PASS"]
print(f"\n{len(rows) - len(bad)} of {len(rows)} checks passed; results: {results}")
sys.exit(1 if bad or not rows else 0)
PY
rc=$?
echo "work dir (captures, raw JSON): $out"
exit $rc
