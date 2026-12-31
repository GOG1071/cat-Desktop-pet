#!/usr/bin/env bash
# Acceptance of phase 5 (integration): workspace build, the native helper links no webkit/gtk, blit_world_test, then in a
# private headless Sway (run.sh; never the user's session): CatCursorPet with renderer "" runs the native helper and no
# WebKitWebProcess is under that helper, and killing the helper makes the WebKit helper take over with the reason logged.
#   bash tools/sway-headless/accept-integration.sh
set -u
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
cd "$repo/rust" || exit 2
cargo_cmd() { if command -v mise >/dev/null 2>&1; then nice mise x rust@1.100.1 -- cargo "$@"; else nice cargo "$@"; fi; }
fail() { echo "ACCEPT-INTEGRATION FAIL: $*" >&2; exit 1; }

echo "== workspace build (release)"
cargo_cmd build --release --locked 2>&1 | tail -2
target=${CARGO_TARGET_DIR:-$repo/rust/target}
bin="$target/release"
for b in CatCursorPet CatCursorPetOverlay CatCursorPetNative; do [ -x "$bin/$b" ] || fail "no $bin/$b"; done

echo "== CatCursorPetNative links no webkit or gtk"
ldd "$bin/CatCursorPetNative" | tee "${TMPDIR:-/tmp}/accept-integration-ldd.txt" | grep -q "not found" && fail "unresolved libraries"
grep -E "libwebkit|libgtk" "${TMPDIR:-/tmp}/accept-integration-ldd.txt" && fail "CatCursorPetNative links webkit or gtk"
echo "ok"

echo "== blit_world_test"
cargo_cmd test -p overlay-native --test blit_world_test 2>&1 | grep -E "^test result|FAILED|^error"
[ "${PIPESTATUS[0]}" = 0 ] || fail "blit_world_test"

echo "== headless Sway: native helper, then fallback"
export CATPET_BIN_DIR="$bin"
bash "$here/run.sh" --output 1920x1080 -- bash -c '
  set -u
  d="$XDG_DATA_HOME/CatCursorPet"; mkdir -p "$d"
  echo "{\"renderer\":\"\",\"sound\":false,\"mode\":\"roam\",\"maxFps\":30}" > "$d/settings.json"
  log="$d/runtime_rust.log"
  "$CATPET_BIN_DIR/CatCursorPet" >"$CATPET_SWAY_ROOT/app.log" 2>&1 &
  app=$!
  die() { echo "ACCEPT-INTEGRATION FAIL: $*" >&2; echo "--- runtime_rust.log"; cat "$log" >&2; kill $app 2>/dev/null; exit 1; }
  waitfor() { # waitfor <secs> <command...>: poll until the command succeeds
    local n=$(( $1 * 5 )); shift
    for _ in $(seq 1 $n); do "$@" && return 0; sleep 0.2; done; return 1
  }
  ready_count() { local n; n=$(grep -c "PET READY" "$log" 2>/dev/null || true); echo "${n:-0}"; }
  ready1() { [ "$(ready_count)" -ge 1 ]; }
  ready2() { [ "$(ready_count)" -ge 2 ]; }
  # child_named <parent> <binary>: comm is cut at 15 characters, so match the executable name
  child_named() { local p; for p in $(pgrep -P "$1"); do [ "$(basename "$(readlink /proc/$p/exe 2>/dev/null)")" = "$2" ] && { echo "$p"; return 0; }; done; return 1; }
  tree() { local p; for p in $(pgrep -P "$1"); do echo "$p"; tree "$p"; done; }
  waitfor 40 ready1 || die "no ready from the native helper"
  native=$(child_named $app CatCursorPetNative)
  [ -n "$native" ] || die "CatCursorPetNative is not a child of the app"
  grep -q "native helper (CatCursorPetNative) started" "$log" || die "the log does not say the native helper started"
  # The panel web view is built at startup (rust/src/main.rs), so the app has its own WebKitWebProcess; only the helper tree is checked.
  for p in $(tree "$native"); do
    [ "$(cat /proc/$p/comm 2>/dev/null)" = WebKitWebProces ] && die "a WebKitWebProcess runs under the native helper"
  done
  echo "ok: native helper pid $native is ready and has no WebKitWebProcess in its tree (the panel webview is outside it)"
  kill -KILL "$native"
  waitfor 40 ready2 || die "the WebKit helper did not become ready after the native helper was killed"
  grep -q "native helper exited after ready (killed by signal 9); falling back to WebKit" "$log" || die "the exit reason was not logged"
  child_named $app CatCursorPetOverlay >/dev/null || die "CatCursorPetOverlay is not running after the fallback"
  echo "ok: WebKit helper took over; log: $(grep "falling back" "$log" | head -1)"
  kill $app 2>/dev/null; wait $app 2>/dev/null
  exit 0
'
rc=$?
[ $rc = 0 ] || fail "headless Sway run exited $rc"
echo "ACCEPT-INTEGRATION OK"
