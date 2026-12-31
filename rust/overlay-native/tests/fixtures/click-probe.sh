#!/usr/bin/env bash
# Click probe for accept-host.sh: runs inside a foot window below the overlay, turns on SGR mouse reporting and appends
# every byte it receives to $PROBE_OUT (a press arrives as ESC [ < 0 ; col ; row M). File not growing = no click arrived.
printf '\033[?1000h\033[?1006h'
stty raw -echo
touch "$PROBE_OUT.ready"
cat > "$PROBE_OUT"
