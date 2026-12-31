#!/usr/bin/env bash
# Phase 7: real-session A/B on the live Hyprland + NVIDIA desktop (README scenario: 8 cats, roam, size 160%, 60 fps, sound
# off, the 3840x2160 monitor). (A) renderer "gl" = WebKit helper, (B) renderer "" = native helper, source build of this tree.
# Per renderer one app start, a warm-up, then AB_RUNS measured windows: CPU per process (cpu.sh live, /proc utime+stime), RAM
# (PSS per process group, /proc/<pid>/smaps_rollup), GPU % and VRAM MB per process (`nvidia-smi pmon -s um`, sm and fb).
# Pass: B whole app <= 40% of one core (user decision, replaces the plan's provisional 25%). The B/A ratio is information.
# Writes plans/native-linux-renderer/results-real.md; exits non-zero on a miss or when the run could not happen.
#
# IT RUNS ON THE USER'S LIVE SCREEN. It stops the user's installed CatCursorPet (only the PIDs of `pgrep -x`), saves and
# restores settings.json, and restarts the installed app detached at the end (also on error or Ctrl-C). It refuses to run
# while gpu-screen-recorder is running, since the cats would appear in the recording.
#
#   bash tools/real-session/ab.sh        Env: AB_WARM (45 s), AB_SECS (25 s per window), AB_RUNS (3), AB_RESULTS (output path)
set -u
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
warm=${AB_WARM:-45}; secs=${AB_SECS:-25}; runs=${AB_RUNS:-3}
results=${AB_RESULTS:-$repo/plans/native-linux-renderer/results-real.md}
target=${CARGO_TARGET_DIR:-$repo/rust/target}; bin="$target/release"
data="${XDG_DATA_HOME:-$HOME/.local/share}/CatCursorPet"
settings="$data/settings.json"
out=$(mktemp -d "${TMPDIR:-/tmp}/catpet-ab.XXXXXX")
uid=$(id -u)
fail() { echo "AB FAIL: $*" >&2; exit 1; }

# ---- preflight (comm names are cut at 15 characters, so pgrep -x needs the cut name)
[ -z "$(pgrep -x gpu-screen-reco)" ] || fail "gpu-screen-recorder is running; the cats would show up in the recording. Stop it first."
for b in CatCursorPet CatCursorPetOverlay CatCursorPetNative; do [ -x "$bin/$b" ] || fail "no $bin/$b (build: cd rust && cargo build --release --locked)"; done
command -v nvidia-smi >/dev/null && command -v hyprctl >/dev/null || fail "needs nvidia-smi and hyprctl"
[ -f "$settings" ] || fail "no $settings"

mon=$(hyprctl monitors -j | python3 -c '
import sys, json
for i, m in enumerate(json.load(sys.stdin)):
    if (m["width"], m["height"]) == (3840, 2160): print(i + 1); break')
[ -n "$mon" ] || fail "no 3840x2160 monitor in hyprctl monitors"

# ---- the user's app: remember how it was started, save settings
user_pids=$(pgrep -x -u "$uid" CatCursorPet; pgrep -x -u "$uid" CatCursorPetOve; pgrep -x -u "$uid" CatCursorPetNat)
orig_cmd=
for p in $(pgrep -x -u "$uid" CatCursorPet); do orig_cmd=$(tr '\0' '\n' < /proc/$p/cmdline | head -50 | tr '\n' '\001'); break; done
cp -p "$settings" "$out/settings.json.bak" || fail "cannot back up settings.json"
echo "settings backed up to $out/settings.json.bak; user app pids: $(echo $user_pids)"

app=
stop_ours() {
  [ -n "$app" ] || return 0
  local p
  for p in $(descendants "$app") "$app"; do kill "$p" 2>/dev/null; done
  for _ in $(seq 1 50); do kill -0 "$app" 2>/dev/null || break; sleep 0.1; done
  kill -0 "$app" 2>/dev/null && kill -KILL "$app" 2>/dev/null
  wait "$app" 2>/dev/null; app=
}
descendants() { local c; for c in $(pgrep -P "$1"); do echo "$c"; descendants "$c"; done; }
restore() {
  stop_ours
  cp -p "$out/settings.json.bak" "$settings" && echo "settings.json restored"
  if [ -n "$orig_cmd" ] && [ -z "$(pgrep -x -u "$uid" CatCursorPet)" ]; then
    IFS=$'\001' read -r -a argv <<< "$orig_cmd"
    setsid -f "${argv[@]}" >/dev/null 2>&1 < /dev/null && echo "restarted ${argv[*]}"
  fi
}
trap restore EXIT
trap 'exit 130' INT TERM

# stop ONLY the user's own app processes (the PIDs found above), never by name pattern
for p in $user_pids; do kill "$p" 2>/dev/null; done
for _ in $(seq 1 100); do
  alive=0; for p in $user_pids; do kill -0 "$p" 2>/dev/null && alive=1; done
  [ $alive = 0 ] && break; sleep 0.1
done
for p in $user_pids; do kill -0 "$p" 2>/dev/null && { echo "pid $p ignored SIGTERM; SIGKILL (it is the user's own app pid)"; kill -KILL "$p" 2>/dev/null; }; done
sleep 1

write_settings() { # renderer
  python3 - "$settings" "$out/settings.json.bak" "$1" "$mon" <<'PY'
import sys, json
path, bak, renderer, mon = sys.argv[1:5]
s = json.load(open(bak))
names = ["kitsune", "mochi", "calico", "ragdoll", "galaxy", "tabby", "tuxedo"]
s.update({"coat": "siamese", "scale": 1.6, "sound": False, "mode": "roam", "maxFps": 60, "renderer": renderer, "yarnEnabled": True,
          "showOutline": True, "showShadow": True, "monitorIndex": int(mon), "visible": True, "hotkeysEnabled": False,
          "extraCats": [{"coat": n, "mode": "roam", "scale": 1.6} for n in names]})
json.dump(s, open(path, "w"))
PY
}

run_one() { # tag renderer
  local tag=$1 renderer=$2 log="$data/runtime_rust.log" t_start
  echo "== $tag: renderer '${renderer}', warm-up ${warm}s, ${runs} x ${secs}s"
  write_settings "$renderer"
  t_start=$(date +%s)   # the app truncates runtime_rust.log at start, so "ready" = a log written since now that says PET READY
  "$bin/CatCursorPet" > "$out/app-$tag.log" 2>&1 < /dev/null &
  app=$!
  local ok=0
  for _ in $(seq 1 300); do
    [ "$(stat -c %Y "$log" 2>/dev/null || echo 0)" -ge "$t_start" ] && grep -q "PET READY" "$log" 2>/dev/null && { ok=1; break; }
    kill -0 "$app" 2>/dev/null || break; sleep 0.2
  done
  cp "$log" "$out/runtime-$tag.log" 2>/dev/null
  [ $ok = 1 ] || { echo "no PET READY for $tag; see $out/runtime-$tag.log" >&2; return 1; }
  sleep "$warm"
  cp "$log" "$out/runtime-$tag.log" 2>/dev/null
  # concurrent samplers over the measured phase: GPU (pmon, 1 Hz) and RAM (PSS every 5 s)
  nvidia-smi pmon -s um -d 1 -c $((secs * runs + 2)) > "$out/pmon-$tag.txt" 2>&1 &
  local pm=$!
  python3 "$here/ab_ram.py" "$app" $((secs * runs)) > "$out/ram-$tag.jsonl" 2>"$out/ram-$tag.err" &
  local rm=$!
  CATPET_CPU_RAW="$out/cpu-raw-$tag.jsonl" bash "$repo/tools/sway-headless/cpu.sh" live --secs "$secs" --runs "$runs" > "$out/cpu-$tag.md" 2>&1
  wait "$pm" "$rm" 2>/dev/null
  { echo $app; descendants "$app"; } > "$out/pids-$tag.txt"
  cp "$out/pmon-$tag.txt" "$out/pmon-$tag.keep"
  stop_ours
  sleep 3
}

run_one A gl || fail "run A did not start"
run_one B "" || fail "run B did not start"

# ---- results
python3 "$here/ab_report.py" "$out" "$results" "$warm" "$secs" "$runs" "$mon"
rc=$?
echo "work dir: $out"
exit $rc
