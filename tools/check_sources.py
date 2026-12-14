#!/usr/bin/env python3
"""Ask every outside data source of gpxfilm one small question, live, and tell which of them answer with sensible data.

    python tools/check_sources.py

One line per source: its name, the time it took, and OK or FAIL with a short reason; a source that fails is asked a second
time first. The exit status is 1 when any source fails. The questions go through the functions the program itself uses, so
with its User-Agent, timeouts and pauses, and with an empty cache, so every answer comes from the server. Run it before
every release; the tests stay offline.
"""
from __future__ import annotations

import math
import os
import shutil
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import urlparse

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
os.environ["GPXFILM_CACHE_DIR"] = tempfile.mkdtemp(prefix="gpxfilm-check-")   # read when gpxfilm.net is imported

import numpy as np  # noqa: E402
from PIL import ImageFont  # noqa: E402

from gpxfilm import osm  # noqa: E402
from gpxfilm.geo import Layout, prep_track, read_gpx  # noqa: E402
from gpxfilm.net import CACHE  # noqa: E402
from gpxfilm.sources import AERIAL, AERIAL_PROBES, MAPS  # noqa: E402
from gpxfilm.task import Message, Task, running  # noqa: E402
from gpxfilm.terrain import ground_profile  # noqa: E402
from gpxfilm.text import Fonts  # noqa: E402
from gpxfilm.tiles import Failed, load_tile, tile_url  # noqa: E402

# The probe track: from the summit of Kasprowy Wierch (1987 m) down to the Murowaniec hut, in the Polish Tatras.
SUMMIT = (49.23181, 19.98159)
GPX = ('<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1"><trk><trkseg>'
       '<trkpt lat="49.23181" lon="19.98159"><ele>1987</ele></trkpt><trkpt lat="49.23760" lon="19.99440"><ele>1750</ele></trkpt>'
       '<trkpt lat="49.24340" lon="20.00710"><ele>1500</ele></trkpt></trkseg></trk></gpx>')


def tile(url: str, zmax: int, lat: float, lon: float) -> str:
    """One tile of a map source at the given place: it must be a whole image of the asked size that shows something."""
    z = min(15, zmax)
    n = 2 ** z
    x, y = int((lon + 180) / 360 * n), int((1 - math.asinh(math.tan(math.radians(lat))) / math.pi) / 2 * n)
    wms = "{bbox}" in url
    ts = 512 if wms else 256
    got = load_tile(tile_url(url, z, x, y, ts), CACHE / "probe", ts, wms)
    if isinstance(got, int):                          # the server has tiles of the other size; the program then asks for those
        ts = got
        got = load_tile(tile_url(url, z, x, y, ts), CACHE / "probe", ts, wms)
    assert got is not None, "no data at the probe point"
    assert not isinstance(got, Failed), "no answer" if got.silent else "an error or not an image"
    assert got[0].shape == (ts, ts, 3), f"image {got[0].shape[1]}x{got[0].shape[0]}, expected {ts}x{ts}"
    assert float(got[0].std()) > 4, "an even image, no picture in it"
    return f"{ts}x{ts} px, zoom {z}"


def elevation() -> str:
    m = float(ground_profile(np.array([SUMMIT[0]]), np.array([SUMMIT[1]]))[0])
    assert 1850 < m < 2050, f"{m:.0f} m at the summit of Kasprowy Wierch (1987 m)"
    return f"{m:.0f} m at the summit of Kasprowy Wierch"


def peaks(server: str) -> str:
    osm.SERVERS = (server,)
    try:
        found = osm.fetch_peaks(tr, 3000)
    finally:
        osm.SERVERS = SERVERS
    assert found, said[-1].strip() if said else "no peaks"
    assert all(tags.get("name") for _ele, _x, _y, tags in found), "a peak without a name"
    ele = [e for e, _x, _y, tags in found if "Kasprowy Wierch" in tags["name"]]     # "Kasprov vrch / Kasprowy Wierch"
    assert ele and 1950 < ele[0] < 2020, f"Kasprowy Wierch: {ele[0]:.0f} m" if ele else "no Kasprowy Wierch"
    return f"{len(found)} peaks, Kasprowy Wierch {ele[0]:.0f} m"


def places() -> str:
    found = osm.fetch_places(tr, 10000)
    assert found, said[-1].strip() if said else "no places"
    names = [tags.get("name") for _x, _y, tags in found]
    assert all(names) and "Zakopane" in names, "no Zakopane among the places"
    return f"{len(found)} places, the first is {names[0]}"


def map_data() -> str:
    tags = [e.get("tags", {}) for e in osm.fetch_osm(tr, lay)["elements"]]
    assert tags, said[-1].strip() if said else "nothing in the frame"
    huts = [t["name"] for t in tags if t.get("tourism") == "alpine_hut"]
    named = [t for t in tags if t.get("natural") == "peak" and t.get("name")]
    ways = sum(1 for t in tags if "highway" in t)
    assert huts and named and ways, f"{len(huts)} huts, {len(named)} named peaks, {ways} ways"
    return f"{ways} ways, {len(named)} named peaks, hut: {huts[0]}"


def place() -> str:
    name, region = osm.place_name(*SUMMIT, "pl")
    assert name and region, f"place {name!r}, region {region!r}"
    return f"{name}, {region}"


def country() -> str:
    got = osm.country_info(tr)
    assert got and got[2] == "PL", f"{got!r} instead of Poland"
    return f"{got[1]} ({got[2]})"


def fonts() -> str:
    paths = Fonts().paths
    for key, (family, _weight) in Fonts.FAM.items():
        assert paths[key] and CACHE in paths[key].parents, f"{family} was not downloaded"
        assert ImageFont.truetype(str(paths[key]), 20).getname()[0].startswith(family), f"{paths[key].name} is not {family}"
    return ", ".join(sorted({family for family, _weight in Fonts.FAM.values()}))


SERVERS = osm.SERVERS
checks = [("terrain: Mapterhorn", elevation)]
checks += [(f"map {name}: {urlparse(url).hostname.replace('{s}.', '')}", lambda url=url, zmax=zmax: tile(url, zmax, *SUMMIT)) for name, (url, zmax, _credit) in MAPS.items()]
checks += [(f"aerial {cc}: {urlparse(src[0]).hostname}", lambda src=src, at=at: tile(src[0], src[1], *at))
           for cc in sorted(AERIAL_PROBES) for src, at in zip(AERIAL[cc], AERIAL_PROBES[cc])]
checks += [(f"Overpass peaks: {urlparse(server).hostname}", lambda server=server: peaks(server)) for server in SERVERS]
checks += [("Overpass places", places), ("Overpass map data, huts", map_data), ("Nominatim place name", place),
           ("Natural Earth countries", country), ("Google Fonts", fonts)]

said: list[str] = []                                  # what the engine reported during the check under way
failed = 0
with running(Task(lambda event: said.append(event.text) if isinstance(event, Message) else None)):
    (CACHE / "probe.gpx").write_text(GPX)
    tr = prep_track(read_gpx(CACHE / "probe.gpx"))
    lay = Layout(tr, 1920, 1080)
    for name, ask in checks:
        start = time.monotonic()
        why = ""                                      # why the first try failed
        for _try in range(2):                         # a source that fails is asked once more before it counts as failing
            shutil.rmtree(CACHE, ignore_errors=True)  # an empty cache for every question
            CACHE.mkdir(parents=True)
            said.clear()
            try:
                line = f"OK    {ask()}" + (f"  (on the second try; the first: {why})" if why else "")
                break
            except Exception as e:  # noqa: BLE001 – whatever went wrong is the reason to show
                why = f"{type(e).__name__ + ': ' if not isinstance(e, AssertionError) else ''}{str(e)[:90]}"
                line = f"FAIL  {why}"
        failed += line.startswith("FAIL")
        print(f"{name:48s} {time.monotonic() - start:5.1f} s  {line}", flush=True)
shutil.rmtree(CACHE, ignore_errors=True)
print(f"\nSources: {len(checks)}, failing: {failed}")
sys.exit(1 if failed else 0)
