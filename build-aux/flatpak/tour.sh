#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The development app in its sandbox: its permissions, a film of each kind
# made by the command there, and the tour of the window (tests/tour.sh says
# what that is) with a film saved through the document portal, as the
# dialog of the system gives a file. The film of the window must have the
# same frames as that of the command.
#
# The app is installed from REPO, which flatpak-builder made, into a folder
# of this run, with the runtimes of the user; the apps and the settings of
# the user are not touched. The screen is an Xvfb, the session bus and the
# home are of this run, and the app has no network.
#
# Usage: build-aux/flatpak/tour.sh REPO
#   RUNTIMES  the installation with org.gnome.Platform (~/.local/share/flatpak)
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
repo=$(realpath "$1")
id=me.bojanowski.Gpxfilm.Devel
fixtures=$root/tests/fixtures
work=$(mktemp -d "$root/build/flatpak-tour.XXXXXX")
# Its sockets have paths of at most 107 bytes.
runtime=$(mktemp -d)
trap 'rm -rf "$work" "$runtime"' EXIT

FLATPAK_SYSTEM_DIR=${RUNTIMES:-$HOME/.local/share/flatpak}
FLATPAK_USER_DIR=$work/installed
export FLATPAK_SYSTEM_DIR FLATPAK_USER_DIR
flatpak install --user --noninteractive --no-deps --no-related "$repo" "$id" > "$work/install" 2>&1 ||
    { cat "$work/install"; exit 1; }

flatpak info --user --show-permissions "$id" | tee "$work/permissions"
cat > "$work/expected" << 'EXPECTED'
[Context]
shared=network;ipc;
sockets=wayland;fallback-x11;
devices=dri;
EXPECTED
status=0
# The order of the words is that of Flatpak.
words() { tr ';=' '\n\n' < "$1" | grep . | sort; }
if [ "$(words "$work/permissions")" != "$(words "$work/expected")" ]; then
    echo "these are not the permissions the app is to have"
    status=1
fi

own=$work/home/.var/app/$id
mkdir -p "$own/cache" "$own/data/files" "$work/films"
cp -r "$fixtures/cache" "$own/cache/gpxfilm"
mkdir -p "$own/cache/gpxfilm/osm"
sed -n 's/^answer \([a-z-]*\) \([0-9a-f]*\)$/\1 \2/p' "$root/tests/tour.sh" | while read -r name hash; do
    cp "$fixtures/osm/$name.json" "$own/cache/gpxfilm/osm/$hash.json"
done
cat > "$work/in-session.sh" << 'SESSION'
set -eu
in_sandbox() { flatpak run --user --no-a11y-bus --unshare=network --filesystem="$fixtures:ro" \
    --filesystem="$root/crates/engine/data:ro" "$@"; }
command_makes() {
    name=$1
    shift
    in_sandbox --command=gpxfilm-cli "$id" "$fixtures/SLAD.gpx" --size 1280x720 --fps 30 --crf 20 \
        --language en --outro --map-style night --counters --km-markers "$@" \
        -o "$own/data/files/$name.mp4" > "$work/$name.log" 2>&1 || cat "$work/$name.log"
}
command_makes h264
command_makes hevc --codec hevc
command_makes h264-card --hardware
command_makes hevc-card --hardware --codec hevc

# The portal gives the file as the dialog of the system would.
: > "$work/films/window.mp4"
given=$(flatpak document-export --app="$id" --allow-write "$work/films/window.mp4")
# The sandbox has the files of the portal elsewhere.
given=/run/flatpak/doc/${given#*/doc/}
in_sandbox --env=GSK_RENDERER=cairo --env=GTK_A11Y=none \
    --env=GPXFILM_DEBUG_TOUR= --env=GPXFILM_DEBUG_GPX="$fixtures/SLAD.gpx" \
    --env=GPXFILM_DEBUG_FILES="$own/data/files" --env=GPXFILM_DEBUG_OUTPUT="$given" \
    "$id" 2>&1 | tee "$work/told"
SESSION
export work own id fixtures root
env -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS HOME="$work/home" XDG_RUNTIME_DIR="$runtime" \
    XDG_CONFIG_HOME="$work/home/.config" XDG_DATA_HOME="$work/home/.local/share" \
    XDG_CACHE_HOME="$work/home/.cache" \
    xvfb-run -a -s "-screen 0 1920x1200x24" \
    dbus-run-session -- timeout 280 sh "$work/in-session.sh" || status=1
grep -q "^tour: .* 0 problems$" "$work/told" || status=1

made=$own/data/files
for film in h264 hevc h264-card hevc-card; do
    codec=$(ffprobe -v error -select_streams v -show_entries stream=codec_name -of csv=p=0 "$made/$film.mp4" || true)
    echo "$film: ${codec:-no film}"
    [ "$codec" = "${film%-card}" ] || status=1
done
frames() { ffmpeg -v error -i "$1" -f framemd5 - | grep -v "^#"; }
frames "$work/films/window.mp4" > "$work/window.md5"
frames "$made/h264.mp4" > "$work/command.md5"
if [ -s "$work/window.md5" ] && cmp -s "$work/window.md5" "$work/command.md5"; then
    echo "the window and the command make the same frames"
else
    echo "the frames of the window and of the command differ"
    status=1
fi
exit "$status"
