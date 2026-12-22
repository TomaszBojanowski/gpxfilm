#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Stands in for ffmpeg in the tests: keeps its arguments, the frames
# it was given and which files were next to the film while it was
# being written, and writes a film of one word. The film is the last argument.
case "$*" in *-encoders*) echo "libx264 libopenh264 libx265 h264_vaapi hevc_vaapi libsvtav1 libaom-av1"; exit ;; esac
# Trying a graphics card.
case "$*" in *lavfi*) exit ;; esac
for film; do :; done
printf '%s\n' "$@" > "$film.args"
cat > "$film.frames"
ls "$(dirname "$film")" > "$film.files"
echo film > "$film"
