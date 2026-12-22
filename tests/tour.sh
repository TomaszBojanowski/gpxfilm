#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# A tour of the window (crates/app/src/tour, debug builds) on an invisible X
# server: it uses the window as a person does and checks what comes of it,
# and at the end that it used everything that can be clicked. It also fails
# when GTK or GLib print a warning.
#
# Away from the session of whoever runs it: no session bus, no portals,
# settings in memory, folders of its own, and a proxy that does not answer,
# so that whatever asks the network fails. The terrain model comes from the
# tiles of tests/fixtures, and the answers of OpenStreetMap about SLAD.gpx
# from tests/fixtures/osm: they are put where the cache keeps them, under the
# hash of the question (crates/engine/src/map/osm.rs). A question that has
# changed would find none, and the tour would miss the names on the map.
#
# The film the tour exports must have the same frames as the one of the
# command with the same options, and an export that is stopped leaves no file.
#
# Usage: tour.sh PROGRAM COMMAND
#   TOUR_PICTURES  a folder to keep the pictures of the window in
#   TOUR_CACHE     a cache of the program with the maps, in place of the
#                  tiles of the tests
#   GSETTINGS_SCHEMA_DIR and GPXFILM_LOCALEDIR are set by `meson test`.
set -eu
program=$(realpath "$1")
command=$(realpath "$2")
fixtures=$(cd "$(dirname "$0")" && pwd)/fixtures

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -m 700 "$work/runtime" "$work/cache" "$work/files"
cp -r "${TOUR_CACHE:-$fixtures/cache}" "$work/cache/gpxfilm"
mkdir -p "$work/cache/gpxfilm/osm"
answer() {
    cp "$fixtures/osm/$1.json" "$work/cache/gpxfilm/osm/$2.json"
}
answer slad 770ee6094499bdbbfd93b5c3581ae6223618caff2741af62701cdecc073d217d

answer slad-peaks d2a3541a669272a60f140a27b93051024dbdd38b2a95dae72d0d2673cbebf3c7
answer slad-places 455567d5ba35f25ab4a34ccceaec26cb8829f2141f3dcd4f3c02977474cdc796

status=0
env -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS \
    XDG_RUNTIME_DIR="$work/runtime" XDG_CACHE_HOME="$work/cache" \
    XDG_CONFIG_HOME="$work" XDG_DATA_HOME="$work" \
    GDK_BACKEND=x11 GSK_RENDERER=cairo GTK_A11Y=none ADW_DISABLE_PORTAL=1 \
    GDK_DEBUG=no-portals GSETTINGS_BACKEND=memory ALL_PROXY=http://127.0.0.1:1 \
    GPXFILM_DEBUG_TOUR="${TOUR_PICTURES:-}" GPXFILM_DEBUG_GPX="$fixtures/SLAD.gpx" \
    GPXFILM_DEBUG_FILES="$work/files" \
    xvfb-run -a -s "-screen 0 1920x1200x24" \
    timeout 240 "$program" > "$work/told" || status=$?
cat "$work/told"
if [ "$status" != 0 ]; then
    echo "the program ended with $status"
fi
# xvfb-run sends both outputs of the program to one. The clock of the frames
# of GDK is at odds with an X server without a screen.
if grep -E -- '-(WARNING|CRITICAL|ERROR) \*\*' "$work/told" | grep -qv gdk_frame_timings; then
    echo "GTK or GLib warned"
    status=1
fi
grep -q "^tour: .* 0 problems$" "$work/told" || status=1

GPXFILM_CACHE_DIR="$work/cache/gpxfilm" ALL_PROXY=http://127.0.0.1:1 \
    "$command" "$fixtures/SLAD.gpx" --size 1280x720 --fps 30 --crf 20 --language en \
    --outro --map-style night --counters --km-markers \
    -o "$work/files/command.mp4" > /dev/null 2>&1 || status=1
frames() {
    ffmpeg -v error -i "$work/files/$1.mp4" -f framemd5 - | grep -v "^#"
}
frames window > "$work/window.md5"
frames command > "$work/command.md5"
if [ -s "$work/window.md5" ] && cmp -s "$work/window.md5" "$work/command.md5"; then
    echo "the window and the command make the same $(wc -l < "$work/window.md5") frames"
else
    echo "the frames of the window and of the command differ"
    status=1
fi
for left in "$work"/files/*.part.mp4 "$work"/cache/gpxfilm/unfinished/* "$work"/files/stopped.mp4 "$work"/files/left.mp4; do
    if [ -e "$left" ]; then
        echo "a stopped export left $(basename "$left")"
        status=1
    fi
done
exit "$status"
