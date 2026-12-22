#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Stands in for an ffmpeg that takes frames for as long as they come. Left
# to end by itself, it writes a note next to the film; one that is stopped
# is ended before that. The film is the last argument.
case "$*" in *-encoders*) echo "libopenh264"; exit ;; esac
for film; do :; done
cat > "$film"
echo ended > "$film.ended-by-itself"
