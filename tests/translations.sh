#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Every translation of po/LINGUAS is valid and complete, without fuzzy or
# obsolete (#~) entries and without a comment line of a lone "#", which an
# edit of the flags can leave. After `ninja -C build gpxfilm-update-po`,
# `msgattrib --no-obsolete` removes the obsolete entries.
#
# Usage: translations.sh PO_FOLDER
set -eu
po=$1
status=0
# shellcheck disable=SC2013 # words, not lines
for lang in $(grep -v '^#' "$po/LINGUAS"); do
    file="$po/$lang.po"
    if ! stats=$(LC_ALL=C msgfmt --check --statistics --output-file=/dev/null "$file" 2>&1); then
        echo "$lang.po: $stats"
        status=1
        continue
    fi
    case "$stats" in
        *fuzzy* | *untranslated*)
            echo "$lang.po: $stats"
            status=1
            ;;
    esac
    if [ -n "$(msgattrib --only-obsolete "$file")" ]; then
        echo "$lang.po has obsolete entries (#~)"
        status=1
    fi
    if grep -n '^#$' "$file"; then
        echo "$lang.po has comment lines of a lone #"
        status=1
    fi
done
[ $status = 0 ] && echo "every translation is complete, without fuzzy or obsolete entries"
exit $status
