#!/usr/bin/env bash
# Run a command inside a private headless Sway session. Never touches the user's session:
# own XDG_RUNTIME_DIR, XDG_DATA_HOME, XDG_CONFIG_HOME, dbus session and Sway socket.
#
#   run.sh [--output WxH] [--output WxH ...] [--keep] -- command args...
#
# --output   one per output, in order (default 1920x1080). The first replaces the default HEADLESS-1.
#            Outputs are laid out left to right, named HEADLESS-1, HEADLESS-2, ...
# The command gets WAYLAND_DISPLAY, SWAYSOCK, XDG_RUNTIME_DIR, XDG_DATA_HOME, XDG_CONFIG_HOME and CATPET_SWAY_ROOT
# (the private root dir). Its exit code is returned. Env CATPET_SWAY_RENDERER (default: sway's own pick,
# gles2 when it works, else pixman) is passed as WLR_RENDERER.
set -u
outputs=()
while [ $# -gt 0 ]; do
  case "$1" in
    --output) outputs+=("$2"); shift 2 ;;
    --) shift; break ;;
    *) break ;;
  esac
done
[ $# -gt 0 ] || { echo "usage: run.sh [--output WxH]... -- command args..." >&2; exit 2; }
[ ${#outputs[@]} -gt 0 ] || outputs=(1920x1080)

root=$(mktemp -d "${TMPDIR:-/tmp}/catpet-sway.XXXXXX")
chmod 700 "$root"
mkdir -p "$root/run" "$root/data" "$root/config/sway"
chmod 700 "$root/run"
cat > "$root/config/sway/config" <<CFG
# needs swaybg; without it the output is black (measured on this machine)
output * bg #2b5d8a solid_color
default_border none
focus_follows_mouse no
CFG

sway_pid=
cleanup() {
  [ -n "$sway_pid" ] && kill "$sway_pid" 2>/dev/null && wait "$sway_pid" 2>/dev/null
  [ -n "${dbus_pid:-}" ] && kill "$dbus_pid" 2>/dev/null
  rm -rf "$root"
}
trap cleanup EXIT INT TERM

export XDG_RUNTIME_DIR="$root/run" XDG_DATA_HOME="$root/data" XDG_CONFIG_HOME="$root/config" XDG_CACHE_HOME="$root/cache"
unset WAYLAND_DISPLAY SWAYSOCK DISPLAY HYPRLAND_INSTANCE_SIGNATURE I3SOCK
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1
[ -n "${CATPET_SWAY_RENDERER:-}" ] && export WLR_RENDERER="$CATPET_SWAY_RENDERER"

# a private dbus session with NO service activation (so no portals, gvfs or systemd units start)
cat > "$root/dbus.conf" <<DBUS
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:path=$root/run/bus</listen><auth>EXTERNAL</auth>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>
DBUS
dbus-daemon --config-file="$root/dbus.conf" --fork --print-pid > "$root/dbus.pid"
dbus_pid=$(cat "$root/dbus.pid")
export DBUS_SESSION_BUS_ADDRESS="unix:path=$root/run/bus" GTK_USE_PORTAL=0 GIO_USE_VFS=local GVFS_DISABLE_FUSE=1
inner="$root/inner.sh"
cat > "$inner" <<'INNER'
#!/usr/bin/env bash
set -u
sway -c "$XDG_CONFIG_HOME/sway/config" >"$CATPET_SWAY_ROOT/sway.log" 2>&1 &
sway_pid=$!
for _ in $(seq 1 100); do
  sock=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock 2>/dev/null | head -1)
  wl=$(ls "$XDG_RUNTIME_DIR" | grep '^wayland-[0-9]*$' | head -1)
  [ -n "$sock" ] && [ -n "$wl" ] && break
  sleep 0.1
done
[ -n "${sock:-}" ] && [ -n "${wl:-}" ] || { echo "run.sh: sway did not start; see $CATPET_SWAY_ROOT/sway.log" >&2; cat "$CATPET_SWAY_ROOT/sway.log" >&2; kill $sway_pid; exit 3; }
export SWAYSOCK="$sock" WAYLAND_DISPLAY="$wl"
i=1; x=0
for spec in $CATPET_OUTPUTS; do
  [ "$i" -gt 1 ] && swaymsg -q create_output >/dev/null
  w=${spec%x*}; h=${spec#*x}
  swaymsg -q "output HEADLESS-$i resolution ${w}x${h} position $x 0 scale 1" >/dev/null
  x=$((x + w)); i=$((i + 1))
done
"$@"
rc=$?
kill $sway_pid 2>/dev/null; wait $sway_pid 2>/dev/null
exit $rc
INNER
chmod +x "$inner"
export CATPET_SWAY_ROOT="$root" CATPET_OUTPUTS="${outputs[*]}"
"$inner" "$@"
rc=$?
exit $rc
