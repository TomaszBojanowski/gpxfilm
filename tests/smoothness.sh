#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The loop of the window must not be late by more than MOST_LATE_MS while
# the engine opens a file, draws frames and makes a film on threads of its
# own. The time the window was ready but had no core does not count unless
# asked for: it is printed too, and tells how busy the computer was.
# The app measures it (crates/app/src/smoothness.rs, debug builds) on an
# invisible X server, away from the session of whoever runs the tests: no
# session bus, no portals, settings in memory, folders of its own, and a
# proxy that does not answer, so that whatever asks the network fails. The
# terrain model comes from the tiles of tests/fixtures. GTK draws with
# cairo: the other renderers run on the graphics card, and here, on a
# processor busy with the engine, they would measure Mesa.
#
# It also fails when GTK or GLib print a warning.
#
# Usage: smoothness.sh PROGRAM [GPX]
#   GPXFILM_DEBUG_SIZE  the size of the exported film (1280x720)
#   SMOOTHNESS_WHOLE=1  judge the whole delay, with the waiting for a core, as
#                       build-aux/check.sh does: the computer of the author
#                       has cores enough, the runners of CI do not
#   SMOOTHNESS_CACHE    a cache of the program with the maps of GPX, in place
#                       of the tiles of the tests
#   GSETTINGS_SCHEMA_DIR and GPXFILM_LOCALEDIR are set by `meson test`.
set -eu
most_late_ms=50
program=$(realpath "$1")
fixtures=$(cd "$(dirname "$0")" && pwd)/fixtures
gpx=$(realpath "${2:-$fixtures/SLAD.gpx}")

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -m 700 "$work/runtime" "$work/cache"
cp -r "${SMOOTHNESS_CACHE:-$fixtures/cache}" "$work/cache/gpxfilm"

status=0
env -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS \
    XDG_RUNTIME_DIR="$work/runtime" XDG_CACHE_HOME="$work/cache" \
    XDG_CONFIG_HOME="$work" XDG_DATA_HOME="$work" \
    GDK_BACKEND=x11 GTK_A11Y=none ADW_DISABLE_PORTAL=1 GDK_DEBUG=no-portals \
    GSK_RENDERER="${GSK_RENDERER:-cairo}" GSETTINGS_BACKEND=memory ALL_PROXY=http://127.0.0.1:1 \
    GPXFILM_DEBUG_SMOOTHNESS="$gpx" \
    xvfb-run -a -s "-screen 0 1920x1200x24" \
    timeout 240 "$program" > "$work/told" || status=$?
cat "$work/told"
if [ "$status" != 0 ]; then
    echo "the program ended with $status"
fi
# xvfb-run sends both outputs of the program to one.
if grep -qE -- '-(WARNING|CRITICAL|ERROR) \*\*' "$work/told"; then
    echo "GTK or GLib warned"
    status=1
fi
awk -v most="$most_late_ms" -v late="${SMOOTHNESS_WHOLE:+4}" '
    # The delay of the window itself, then the whole one.
    BEGIN { late = late ? late : 2 }
    /^error/ { failed = 1 }
    $1 == "opening:" || $1 == "slider:" || $1 == "export:" {
        parts++
        if ($late > most) { print "late by more than " most " ms: " $0; failed = 1 }
    }
    END { exit failed || parts != 3 }' "$work/told" || status=1
exit "$status"
