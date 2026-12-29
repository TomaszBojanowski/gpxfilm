<p align="center">
  <img src="data/icons/hicolor/scalable/apps/me.bojanowski.Gpxfilm.svg" width="128" height="128" alt="">
</p>

<h1 align="center">gpxfilm</h1>

<p align="center">gpxfilm turns the GPX track of a hike, a ride or a run into a film.</p>

<p align="center">
  <a href="https://gpxfilm.bojanowski.me">Website</a> ·
  <a href="#install">Install</a> ·
  <a href="README.pl.md">Polski</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="website/screenshots/film-dark.webp">
    <img src="website/screenshots/film.webp" width="800" alt="The gpxfilm window: a frame of the film with the route on a map of the mountains, the time slider, and the options next to it.">
  </picture>
</p>

## What it does

gpxfilm makes a film of a hike, a ride or a run from its GPX track. The route
draws itself on a terrain map, with the huts, passes, peaks and villages along
it, an elevation profile, and the distance, ascent and time counting up.

- **Intro and outro.** The film can start with a flight from the map of the
  whole country down to the route, and end with a summary card.
- **Photos and stops.** Photos appear where they were taken, matched by time or
  GPS position. The film pauses at longer stops.
- **Backgrounds.** Shaded relief, a hiking map, satellite imagery, official
  aerial photos, or a custom map address.
- **Colors and counters.** The route can be colored by slope, speed, heart rate
  or elevation, and counters can show them as the route is drawn.
- **Export.** Up to 4K at 60 frames per second, as H.264 or HEVC, encoded on the
  processor or the graphics card (VAAPI), with optional music.
- **Any GPX file.** It reads files from many watches, phones and websites, and
  skips GPS jumps.
- **English and Polish**, in the app and, set separately, in the film.

There are two programs: the app `gpxfilm` for GNOME, and the command
`gpxfilm-cli` with the same engine and more options.

## Install

### From the bojanowski.me repository (recommended)

gpxfilm is available as a Flatpak from the bojanowski.me repository, which is
signed and shared with the author's other apps:

    flatpak install --user https://flatpak.bojanowski.me/me.bojanowski.Gpxfilm.flatpakref

Or add the repository once and install from it:

    flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
    flatpak remote-add --user --if-not-exists bojanowski https://flatpak.bojanowski.me/bojanowski.flatpakrepo
    flatpak install --user bojanowski me.bojanowski.Gpxfilm

Updates come with `flatpak update` or in GNOME Software; the GNOME runtime and
ffmpeg come from Flathub.

### Version 0.2, in Python

The first version of gpxfilm, a Python program with its settings in the browser,
is on the branch
[`python`](https://github.com/TomaszBojanowski/gpxfilm/tree/python). It also
runs on macOS but gets no new features:

    pipx install --force git+https://github.com/TomaszBojanowski/gpxfilm@python

Version 1.0 is a complete rewrite and does not read `~/.config/gpxfilm.toml`.

## The command

The Flatpak includes the command too. It can only access the files you allow,
here those in the current folder:

    flatpak run --command=gpxfilm-cli --filesystem="$PWD" me.bojanowski.Gpxfilm track.gpx -o film.mp4

The examples below use just `gpxfilm-cli`:

    # One frame, to check the framing and the labels
    gpxfilm-cli track.gpx --frame-only frame.png

    # A quick draft: 1280×720 at 30 frames per second
    gpxfilm-cli track.gpx --draft -o draft.mp4

    # 4K, with the intro, the outro and aerial photos
    gpxfilm-cli track.gpx -o film.mp4 --intro --outro --map aerial

    # With photos, counters and kilometer markers
    gpxfilm-cli track.gpx -o film.mp4 --photos ~/Pictures/trip --counters --km-markers

`gpxfilm-cli --help` lists every option. `gpxfilm-cli check-sources` sends one
small request to every map service and reports which ones respond.

## Maps and data

gpxfilm downloads the terrain, the map and the aerial photos for the area around
your track from public servers, and keeps them for later films. **Your GPX file
and your photos are not sent anywhere**, but the servers see which area is
requested. With the intro, the requests for nearby peaks and towns include the
start of the track. Every request identifies the program and links to this
project.

In Preferences, under “Map and Data”, you can set your own Nominatim and
Overpass servers, check all the servers and clear downloaded maps and data.

| What | Source |
|---|---|
| Terrain | [Mapterhorn](https://mapterhorn.com/attribution/), from open elevation models |
| Roads, water, places and peaks | © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors, ODbL, through Overpass and Nominatim |
| Hiking map | [OpenTopoMap](https://opentopomap.org/about), CC BY-SA |
| Satellite imagery | [EOxCloudless](https://cloudless.eox.at/) 2016 by EOX, CC BY 4.0, with modified Copernicus Sentinel data |
| Aerial photos | public institutions in each country; the film credits the one it uses |
| Country borders | [Natural Earth](https://www.naturalearthdata.com/), public domain |

Aerial photos are available for Argentina, Austria, Belgium, Canada (Ontario),
Czechia, Estonia, Finland, France, Germany, Italy (South Tyrol and Trentino),
Japan, Liechtenstein, Luxembourg, the Netherlands, Poland, Portugal, Slovakia,
Spain, Switzerland and the United States. Elsewhere, satellite imagery is used
instead. Their licenses are in
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).

The map credit is in the corner of the film. **Keep it visible when you publish
the film**: the map licenses require it. A film that uses the hiking map is under
CC BY-SA, like the map itself.

## Building

gpxfilm needs GTK 4.24, libadwaita 1.10, Rust 1.92, Meson and, to make films,
ffmpeg with libx264. HEIC photos, the iPhone format, need ffmpeg 8.1 with HEVC.

    meson setup build -Dprofile=development
    ninja -C build
    meson devenv -C build ./crates/gpxfilm

This is a debug build, gpxfilm (Devel). For regular use, set up the build with
`--buildtype=release`. The command alone needs neither GTK nor Meson:

    cargo install --git https://github.com/TomaszBojanowski/gpxfilm gpxfilm-cli

The Flatpak manifests are in `build-aux/flatpak/`, for `org.gnome.Platform//51`;
`me.bojanowski.Gpxfilm.Devel.yml` builds a separate app that installs alongside
the release:

    cd build-aux/flatpak
    flatpak-builder --user --install --force-clean --state-dir=STATE BUILD \
        me.bojanowski.Gpxfilm.Devel.yml

The crates come from `cargo-sources.yml`, so the build needs no network access.
When `Cargo.lock` changes, `cargo-sources.py` regenerates that file and
`build-aux/third-party-licenses.py` the license list. The sandbox can use the
network and the graphics card, but it can only access the files you choose.

`build-aux/check.sh` runs every check: the tests, which compare frames with
reference pictures and need no network, a tour of the whole window on a virtual
display, and checks of the source tree.

## How gpxfilm was made

gpxfilm was made with the help of AI.

## License

© 2026 Tomasz Bojanowski. gpxfilm is free software under the GNU General Public
License, version 3 or later; see [LICENSE](LICENSE). The crates, fonts and data
it includes are listed with their licenses in
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md), and those of the test data
in [tests/fixtures/SOURCES.md](tests/fixtures/SOURCES.md). Maps and photos keep
the licenses of their sources.