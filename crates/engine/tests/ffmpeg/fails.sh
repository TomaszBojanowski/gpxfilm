#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Stands in for an ffmpeg that fails after it has started the film: half
# a film, a word on the standard error, and an error status. The film is
# the last argument.
case "$*" in *-encoders*) echo "libx264 h264_vaapi"; exit ;; esac
# Trying a graphics card.
case "$*" in *lavfi*) echo "No VA display found" >&2; exit 1 ;; esac
for film; do :; done
echo half > "$film"
echo "Unknown encoder 'libx264'" >&2
exit 1
