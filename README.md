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
    <img src="website/screenshots/film.webp" width="800" alt="The window of gpxfilm: a frame of the film with the route on a map of the mountains, the slider of its time, and the options beside it.">
  </picture>
</p>

## What it does

gpxfilm makes a film of a hike, a ride or a run from its GPX track. The route
draws itself on a map of the terrain, with the huts, passes, peaks and villages
along it, an elevation profile, and the distance, ascent and time counting up.

- **Intro and outro.** The film can start with a flight from the map of the
  whole country down to the route, and end with a card of its numbers.
- **Photos and stops.** Photos appear where they were taken, matched by their
  time or their GPS position. The film waits at the longer stops.
- **Backgrounds.** A relief of the terrain, a hiking map, satellite images,
  official aerial photos, or the address of a map of your own.
- **Colors and counters.** The route can be colored by slope, speed, heart rate
  or elevation, and counters can show them as it goes.
- **Export.** Up to 4K at 60 frames per second, as H.264 or HEVC, on the
  processor or on the graphics card (VAAPI), with music if you like.
- **Any GPX file.** It reads the files of many watches, phones and websites,
  and skips the jumps of the GPS.
- **English and Polish**, in the app and, set apart from it, on the film.

There are two programs: the app `gpxfilm` for GNOME, and the command
`gpxfilm-cli` with the same engine and more options.

## Install

gpxfilm is available as a Flatpak from the bojanowski.me repository, which is
signed and shared with the author's other apps:

    flatpak install --user https://flatpak.bojanowski.me/me.bojanowski.Gpxfilm.flatpakref

Or add the repository once and install from it:

    flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
    flatpak remote-add --user --if-not-exists bojanowski https://flatpak.bojanowski.me/bojanowski.flatpakrepo
    flatpak install --user bojanowski me.bojanowski.Gpxfilm

Updates come with `flatpak update`; the GNOME runtime and ffmpeg come from
Flathub.

### Version 0.2, in Python

The first version of gpxfilm, a Python program with its settings in the browser,
is on the branch [`python`](https://github.com/TomaszBojanowski/gpxfilm/tree/python).
It also runs on macOS and gets no new features:

    pipx install --force git+https://github.com/TomaszBojanowski/gpxfilm@python

Version 1.0 is written anew and does not read `~/.config/gpxfilm.toml`.

## The command

The Flatpak has the command too. It sees only the files you let it see, here
those of the current folder:

    flatpak run --command=gpxfilm-cli --filesystem="$PWD" me.bojanowski.Gpxfilm track.gpx -o film.mp4

Below it is only `gpxfilm-cli`:

    # One frame, to check the framing and the labels
    gpxfilm-cli track.gpx --frame-only frame.png

    # A quick draft: 1280×720 at 30 frames per second
    gpxfilm-cli track.gpx --draft -o draft.mp4

    # 4K, with the intro, the outro and aerial photos
    gpxfilm-cli track.gpx -o film.mp4 --intro --outro --map aerial

    # With photos, counters and markers of the kilometers
    gpxfilm-cli track.gpx -o film.mp4 --photos ~/Pictures/trip --counters --km-markers

`gpxfilm-cli --help` lists every option. `gpxfilm-cli check-sources` asks every
map service one small question and says which of them answer.

## Maps and data

gpxfilm downloads the terrain, the map and the photos of the area of your track
from public servers, and keeps them for the next film. **Your GPX file and your
photos are not sent anywhere**, but the servers see which area is asked for, and
with the intro the questions about the peaks and towns around name the start of
the track. Every request names the program and the address of this project.

In Preferences, under “Map and Data”, you can name your own servers of Nominatim
and Overpass, check all the servers and clear what was downloaded.

| What | Source |
|---|---|
| Terrain | [Mapterhorn](https://mapterhorn.com/attribution/), from open elevation models |
| Roads, water, places and peaks | © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors, ODbL, through Overpass and Nominatim |
| Hiking map | [OpenTopoMap](https://opentopomap.org/about), CC BY-SA |
| Satellite images | [EOxCloudless](https://cloudless.eox.at/) 2016 by EOX, CC BY 4.0, with modified Copernicus Sentinel data |
| Aerial photos | public institutions of each country; the film names the one it uses |
| Borders of countries | [Natural Earth](https://www.naturalearthdata.com/), public domain |

Aerial photos are there for Argentina, Austria, Belgium, Canada (Ontario),
Czechia, Estonia, Finland, France, Germany, Italy (South Tyrol and Trentino),
Japan, Liechtenstein, Luxembourg, the Netherlands, Poland, Portugal, Slovakia,
Spain, Switzerland and the United States. Elsewhere the satellite images take
their place. Their licenses are in
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).

**If you publish a film, keep the credit in its corner visible**: the licenses
of the maps ask for it. A film on the hiking map is under CC BY-SA, as the map
itself.

## Building

gpxfilm needs GTK 4.24, libadwaita 1.10, Rust 1.92, Meson and, to make films,
ffmpeg with libx264. Photos in HEIC, the format of iPhones, need ffmpeg 8.1 with
HEVC.

    meson setup build -Dprofile=development
    ninja -C build
    meson devenv -C build ./crates/gpxfilm

That is a debug build of gpxfilm Devel. For use, set up the build with
`--buildtype=release`. The command alone needs neither GTK nor Meson:

    cargo install --git https://github.com/TomaszBojanowski/gpxfilm gpxfilm-cli

The manifests of the Flatpak are in `build-aux/flatpak/`, for
`org.gnome.Platform//51`; with `me.bojanowski.Gpxfilm.Devel.yml` another
application next to it:

    cd build-aux/flatpak
    flatpak-builder --user --install --force-clean --state-dir=STATE BUILD \
        me.bojanowski.Gpxfilm.Devel.yml

The crates come from `cargo-sources.yml`, without the network during the build;
`cargo-sources.py` makes it again when `Cargo.lock` changes, and
`build-aux/third-party-licenses.py` the list of their licenses. The sandbox has
the network and the graphics card, and no files but those you choose.

`build-aux/check.sh` runs every check: the tests, which compare frames with
reference pictures and need no network, a tour through the whole window on an
invisible screen, and the checks of the source tree.

## How gpxfilm was made

gpxfilm was made with the help of AI.

## License

© 2026 Tomasz Bojanowski. gpxfilm is free software under the GNU General Public
License, version 3 or later; see [LICENSE](LICENSE). The crates, typefaces and
data in it are listed with their licenses in
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md), and those of the test data
in [tests/fixtures/SOURCES.md](tests/fixtures/SOURCES.md). Maps and photos keep
the licenses of their sources.
