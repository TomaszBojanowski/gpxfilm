#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The screenshots of a release, made as those of Harvest and Baseboard: the
# tour (tests/tour.sh) takes them of the released app, in English and in
# Polish, light and dark, with the maps of the real services. For each NAME
# of SHOTS there are
#   data/screenshots/NAME.png                    the window with its shadow,
#                                                in English and light, for the
#                                                metainfo, if it names it;
#   website/screenshots/NAME[-dark][-pl].webp    the window alone, 1400 px
#                                                wide, for the website, which
#                                                draws its shadow, and for the
#                                                READMEs.
#
# The window has corners of 15 px, as libadwaita has them, on a transparent
# background, and not the frame that GTK draws around it on a screen without
# transparency (solid-csd, 5 px). A picture whose corners are not transparent
# is an error.
#
# Usage: build-aux/zrzuty.sh, about a minute and a half after
# the first build. Needs ImageMagick and the network.
set -eu
cd "$(dirname "$0")/.."
metainfo=data/me.bojanowski.Gpxfilm.metainfo.xml.in
SHOTS="film intro labels export"
edge=5
radius=15
site=1400
fixtures=tests/fixtures
work=${XDG_CACHE_HOME:-$HOME/.cache}/gpxfilm/zrzuty
build=$work/build
mkdir -p "$work/maps"

[ -d "$build/meson-info" ] || meson setup "$build" . -Dprofile=default > /dev/null
meson compile -C "$build" > "$work/build.log" 2>&1 || { cat "$work/build.log"; exit 1; }
app=$build/crates/gpxfilm
command=$build/crates/gpxfilm-cli

# The tour has no network: the maps of its films have to be there.
for language in en pl; do
    for size in 640x360 960x540 1280x720; do
        for track in SLAD tatry; do
            GPXFILM_CACHE_DIR=$work/maps "$command" "$fixtures/$track.gpx" --intro \
                --language "$language" --size "$size" --frame-only "$work/frame.png" \
                > "$work/maps.log" 2>&1 || { cat "$work/maps.log"; exit 1; }
        done
    done
done

photograph() { # LANGUAGE LOCALE
    rm -rf "${work:?}/$1"
    mkdir "$work/$1"
    LC_ALL=$2 LANGUAGE=$1 GPXFILM_LOCALEDIR=$build/po GSETTINGS_SCHEMA_DIR=$build/data \
        TOUR_CACHE=$work/maps TOUR_PICTURES=$work/$1 \
        tests/tour.sh "$app" "$command" > "$work/$1.log" 2>&1 || true
    # It also fails when libadwaita warns, as it does while a window with an
    # open row of options turns narrow; that does not show on the pictures.
    grep -q "^tour: .* 0 problems$" "$work/$1.log" || { cat "$work/$1.log"; return 1; }
}
photograph en C.UTF-8 &
english=$!
# Two screens that start at once would take the same number.
sleep 3
photograph pl pl_PL.UTF-8
wait "$english"

# rounded WINDOW WIDTH HEIGHT RADIUS4 OPTIONS... FILE: the window in that size
# with transparent corners, drawn four times as large (RADIUS4 is the radius
# there) and averaged down, so that the curve is smooth.
rounded() {
    from=$1 to_w=$2 to_h=$3 r=$4
    shift 4
    magick -size "$((to_w * 4))x$((to_h * 4))" xc:black +antialias -fill white \
        -draw "roundrectangle 0,0 $((to_w * 4 - 1)),$((to_h * 4 - 1)) $r,$r" \
        -filter Box -resize "${to_w}x$to_h!" "$work/mask.png"
    magick "$from" -filter Lanczos -resize "${to_w}x$to_h!" "$work/mask.png" \
        -alpha off -compose CopyOpacity -composite -strip "$@"
}

# shadowed WINDOW FILE: with a shadow, 32 px around it.
shadowed() {
    magick "$1" -background none -gravity center \
        -extent "$((w + 64))x$((h + 64))" "$work/framed.png"
    magick "$work/framed.png" -alpha extract \
        \( +clone -blur 0x14 -evaluate multiply 0.28 -roll +0+6 \) \
        \( -clone 0 -blur 0x2 -evaluate multiply 0.20 -roll +0+1 \) \
        -delete 0 -compose lighten -composite "$work/shade.png"
    magick -size "$((w + 64))x$((h + 64))" xc:black "$work/shade.png" \
        -alpha off -compose CopyOpacity -composite "$work/shadow.png"
    magick "$work/framed.png" "$work/shadow.png" -compose DstOver -composite -strip "$2"
}

# Fails unless the four corners of a picture are transparent.
check_corners() {
    alphas=$(magick "$1" -alpha extract -format \
        '%[fx:u.p{0,0}+u.p{w-1,0}+u.p{0,h-1}+u.p{w-1,h-1}]' info:)
    [ "$alphas" = 0 ] || { echo "$1: the corners are not transparent"; exit 1; }
}

mkdir -p data/screenshots website/screenshots
for name in $SHOTS; do
    for language in en pl; do
        for style in light dark; do
            magick "$work/$language/$name-1200-$style.png" -shave "${edge}x$edge" \
                -alpha off "$work/window.png"
            w=$(magick identify -format %w "$work/window.png")
            h=$(magick identify -format %h "$work/window.png")
            suffix=
            [ "$style" = light ] || suffix=-dark
            [ "$language" = en ] || suffix=$suffix-pl
            picture=website/screenshots/$name$suffix.webp
            rounded "$work/window.png" "$site" $(((site * h * 2 + w) / (2 * w))) \
                $(((radius * 4 * site * 2 + w) / (2 * w))) \
                -quality 90 -define webp:method=6 "$picture"
            check_corners "$picture"
            [ -z "$suffix" ] || continue
            grep -q "/$name.png<" "$metainfo" || continue
            rounded "$work/window.png" "$w" "$h" $((radius * 4)) "$work/cut.png"
            shadowed "$work/cut.png" "data/screenshots/$name.png"
            check_corners "data/screenshots/$name.png"
        done
    done
done
magick identify -format '%d/%f %wx%h\n' data/screenshots/*.png website/screenshots/*.webp
