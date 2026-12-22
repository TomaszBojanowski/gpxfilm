#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Stands in for an ffmpeg that ends at once with an error status and says
# nothing.
case "$*" in *-encoders*) echo "libx264"; exit ;; esac
exit 1
