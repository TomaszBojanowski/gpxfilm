// SPDX-License-Identifier: GPL-3.0-or-later

// What OpenStreetMap knows about the land around a track: the answers of
// Overpass and Nominatim.

use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;
use tiny_skia::{FillRule, Mask, Path, PathBuilder, Stroke, Transform};

use crate::net::{self, Request};
use crate::view::{View, pixels_per_design_unit};
use crate::{Error, Job, MapNotice, Network, Stage};

// The map changes, and so do the answers about it.
const ANSWER_LIFETIME: Duration = Duration::from_hours(30 * 24);
const OVERPASS_TIMEOUT_S: u64 = 90;
const OVERPASS_TRIES: u32 = 2;
// This server knows Europe alone, and says of the rest of the world that
// nothing is there. Its Europe, less the edges that others share: the
// south, the west, the north and the east edge in degrees.
const EUROPEAN_SERVER: &str = "ovp.dresel.systems";
const EUROPE: [f64; 4] = [38.0, -10.0, 71.0, 40.0];
const NOMINATIM_TIMEOUT_S: u64 = 60;
const NOMINATIM_TRIES: u32 = 3;
// A frame of more land than this shows only its larger roads.
const MOST_LAND_FOR_ALL_ROADS_KM2: f64 = 200.0;
const ROAD_WIDTH: f64 = 1.15;

#[derive(Deserialize)]
struct Answer {
    elements: Vec<Feature>,
    // Why the server gave up: out of time or out of memory.
    remark: Option<String>,
}

// A node, a way or a relation of the map.
#[derive(Deserialize)]
pub(crate) struct Feature {
    #[serde(default)]
    pub(super) tags: HashMap<String, String>,
    // The place of a node,
    lat: Option<f64>,
    lon: Option<f64>,
    // the line of a way,
    #[serde(default)]
    geometry: Vec<Position>,
    // and the lines of the ways of a relation.
    #[serde(default)]
    members: Vec<Member>,
}

#[derive(Deserialize)]
struct Member {
    #[serde(default)]
    role: String,
    #[serde(default)]
    geometry: Vec<Position>,
}

#[derive(Deserialize)]
struct Position {
    lat: f64,
    lon: f64,
}

impl Feature {
    pub(crate) fn tag(&self, name: &str) -> Option<&str> {
        self.tags.get(name).map(String::as_str)
    }

    // The latitude and the longitude of a node, or of the middle of the
    // points of another feature.
    pub(crate) fn position_deg(&self) -> Option<(f64, f64)> {
        if let Some(position) = self.lat.zip(self.lon) {
            return Some(position);
        }
        let points: Vec<&Position> = self.lines().flatten().collect();
        let mean = |of: fn(&Position) -> f64| {
            points.iter().map(|point| of(point)).sum::<f64>() / points.len() as f64
        };
        (!points.is_empty()).then(|| (mean(|point| point.lat), mean(|point| point.lon)))
    }

    // The number its elevation starts with ("2433", "2433,5 m").
    pub(crate) fn elevation_m(&self) -> Option<f64> {
        let elevation = self.tag("ele")?.replace(',', ".");
        elevation.split_whitespace().next()?.parse().ok()
    }

    // Whether it is a lake or another water, with its area.
    pub(crate) fn is_water(&self) -> bool {
        self.tag("natural") == Some("water") && self.lines().next().is_some()
    }

    // The lines of a way or of a relation; the holes of a relation are
    // left out.
    fn lines(&self) -> impl Iterator<Item = &[Position]> {
        std::iter::once(self.geometry.as_slice())
            .chain(
                self.members
                    .iter()
                    .filter(|member| member.role != "inner")
                    .map(|member| member.geometry.as_slice()),
            )
            .filter(|line| !line.is_empty())
    }
}

// The roads, lakes, peaks, huts and places of a frame; nothing when no
// server answered.
pub(super) fn features(view: &View, network: &Network, job: &Job) -> Result<Vec<Feature>, Error> {
    let (north_west, south_east) = view.corners();
    let (north, west) = view.projection.position_deg(north_west);
    let (south, east) = view.projection.position_deg(south_east);
    let frame = format!("{south:.5},{west:.5},{north:.5},{east:.5}");
    let land_km2 =
        (south_east.east_m - north_west.east_m) * (south_east.south_m - north_west.south_m) / 1e6;
    let roads = if land_km2 > MOST_LAND_FOR_ALL_ROADS_KM2 {
        r#"way["highway"~"^(motorway|trunk|primary|secondary|tertiary|track|path|cycleway)$"]"#
    } else {
        r#"way["highway"]"#
    };
    let query = format!(
        r#"[out:json][timeout:60];({roads}({frame});way["natural"="water"]({frame});relation["natural"="water"]({frame});node["natural"~"^(peak|saddle)$"]({frame});node["mountain_pass"="yes"]({frame});nwr["tourism"~"^(alpine_hut|wilderness_hut|viewpoint|attraction)$"]["name"]({frame});nwr["amenity"="parking"]["name"]({frame});node["place"~"^(town|village|hamlet|suburb)$"]["name"]({frame}););out geom tags;"#
    );
    let middle = (f64::midpoint(south, north), f64::midpoint(west, east));
    let found = overpass(&query, middle, network, job)?;
    if found.is_none() {
        job.map_notice(MapNotice::NoFeatures);
    }
    Ok(found.unwrap_or_default())
}

// The peaks with a name and an elevation around a place, as the map has
// them. Asked for in two steps, the peaks around and then those with both
// tags: in one filter the same peaks take some servers close to a minute.
pub(crate) fn peaks(
    place @ (latitude, longitude): (f64, f64),
    radius_m: u32,
    network: &Network,
    job: &Job,
) -> Result<Option<Vec<Feature>>, Error> {
    let query = format!(
        r#"[out:json][timeout:60];node["natural"="peak"](around:{radius_m},{latitude:.5},{longitude:.5});node._["name"]["ele"];out;"#
    );
    overpass(&query, place, network, job)
}

// The cities, towns and villages with a name around a place.
pub(crate) fn settlements(
    place @ (latitude, longitude): (f64, f64),
    radius_m: u32,
    network: &Network,
    job: &Job,
) -> Result<Option<Vec<Feature>>, Error> {
    let query = format!(
        r#"[out:json][timeout:60];node["place"~"^(city|town|village)$"]["name"](around:{radius_m},{latitude:.5},{longitude:.5});out;"#
    );
    overpass(&query, place, network, job)
}

// The answer to a query about a place, from the cache or from the first
// server that gives one; None when none does.
fn overpass(
    query: &str,
    place: (f64, f64),
    network: &Network,
    job: &Job,
) -> Result<Option<Vec<Feature>>, Error> {
    let path = network.cache.join(format!("osm/{}.json", net::hash(query)));
    // A damaged file of the cache is asked for again.
    if let Some(found) = net::kept(&path, Some(ANSWER_LIFETIME))
        .and_then(|bytes| serde_json::from_slice::<Answer>(&bytes).ok())
    {
        return Ok(Some(found.elements));
    }
    if network.unanswered.has(query) {
        return Ok(None);
    }
    for server in network.overpass.iter().filter(|url| knows(url, place)) {
        job.progress(Stage::MapFeatures, 0, 0);
        let request = Request {
            url: server,
            query: Some(query),
            timeout_s: OVERPASS_TIMEOUT_S,
            longest_silence: None,
            tries: OVERPASS_TRIES,
        };
        let answer = net::fetch(&request, job)?
            .map_err(|refusal| refusal.to_string())
            .and_then(|bytes| Ok((elements(&bytes)?, bytes)));
        match answer {
            Ok((elements, bytes)) => {
                net::keep(&path, &bytes)?;
                return Ok(Some(elements));
            }
            Err(reason) => job.map_notice(MapNotice::OverpassFailed {
                server: host(server).into(),
                reason,
            }),
        }
    }
    network.unanswered.add(query);
    Ok(None)
}

// Whether a server of Overpass has the map of a place.
fn knows(url: &str, (latitude, longitude): (f64, f64)) -> bool {
    let [south, west, north, east] = EUROPE;
    let is_in_europe = (south..north).contains(&latitude) && (west..east).contains(&longitude);
    host(url) != EUROPEAN_SERVER || is_in_europe
}

// What an answer holds, or why it is none: a broken server answers with a
// page that describes its error, or with nothing found and a remark that
// it gave up.
fn elements(bytes: &[u8]) -> Result<Vec<Feature>, String> {
    let answer: Answer = serde_json::from_slice(bytes)
        .map_err(|_| "the server sent an error page instead of data".to_owned())?;
    match answer.remark {
        Some(remark) if answer.elements.is_empty() => Err(remark),
        _ => Ok(answer.elements),
    }
}

// The name of the server in an address.
pub(super) fn host(url: &str) -> &str {
    let name = url.split_once("://").map_or(url, |(_, rest)| rest);
    // The servers a, b and c of one service are named without the letter.
    let name = name.strip_prefix("{s}.").unwrap_or(name);
    name.split(['/', '?']).next().unwrap_or(name)
}

// The name of a town or a village, and of its region.
pub(crate) type PlaceNames = (Option<String>, Option<String>);

#[derive(Deserialize)]
struct NamedPlace {
    #[serde(default)]
    address: HashMap<String, String>,
}

// The town or the village at a place and its region, in the language
// asked for.
pub(crate) fn place_name(
    (latitude, longitude): (f64, f64),
    language: &str,
    network: &Network,
    job: &Job,
) -> Result<Result<PlaceNames, String>, Error> {
    let path = network
        .cache
        .join(format!("geo/{latitude:.3}_{longitude:.3}_{language}.json"));
    let read = |bytes: &[u8]| serde_json::from_slice::<NamedPlace>(bytes).ok();
    let mut found = net::kept(&path, Some(ANSWER_LIFETIME)).and_then(|bytes| read(&bytes));
    if found.is_none() {
        let url = format!(
            "{}/reverse?format=jsonv2&lat={latitude:.5}&lon={longitude:.5}&zoom=12&accept-language={language}",
            network.nominatim
        );
        let request = Request {
            url: &url,
            query: None,
            timeout_s: NOMINATIM_TIMEOUT_S,
            longest_silence: None,
            tries: NOMINATIM_TRIES,
        };
        let bytes = match net::fetch(&request, job)? {
            Ok(bytes) => bytes,
            Err(refusal) => return Ok(Err(refusal.to_string())),
        };
        found = read(&bytes);
        if found.is_some() {
            net::keep(&path, &bytes)?;
        }
    }
    let Some(NamedPlace { mut address }) = found else {
        return Ok(Err("the answer is not data of a place".into()));
    };
    let mut first = |kinds: &[&str]| kinds.iter().find_map(|kind| address.remove(*kind));
    Ok(Ok((
        first(&["village", "town", "city", "municipality", "hamlet"]),
        first(&["state", "county", "country"]),
    )))
}

// Where the roads and the water of a frame lie.
pub(super) struct Drawn {
    pub(super) roads: Mask,
    pub(super) water: Mask,
}

pub(super) fn draw(elements: &[Feature], view: &View) -> Drawn {
    let empty = || {
        Mask::new(view.size.width, view.size.height)
            .expect("Settings::check refuses a frame with a zero side")
    };
    let (mut roads, mut water) = (empty(), empty());
    // Whole half pixels.
    let width = (ROAD_WIDTH * pixels_per_design_unit(view.size))
        .round()
        .max(1.0)
        / 2.0;
    let stroke = Stroke {
        width: width as f32,
        ..Stroke::default()
    };
    for element in elements {
        for line in element.lines() {
            if element.tag("natural") == Some("water") {
                if let Some(shore) = path(line, view, true) {
                    water.fill_path(&shore, FillRule::EvenOdd, true, Transform::identity());
                }
            } else if element.tag("highway").is_some()
                && let Some(road) =
                    path(line, view, false).and_then(|road| road.stroke(&stroke, 1.0))
            {
                roads.fill_path(&road, FillRule::Winding, true, Transform::identity());
            }
        }
    }
    Drawn { roads, water }
}

fn path(line: &[Position], view: &View, closed: bool) -> Option<Path> {
    let mut path = PathBuilder::new();
    for (at, place) in line.iter().enumerate() {
        let (x, y) = view.pixel(view.projection.point(place.lat, place.lon));
        if at == 0 {
            path.move_to(x as f32, y as f32);
        } else {
            path.line_to(x as f32, y as f32);
        }
    }
    if closed {
        path.close();
    }
    path.finish()
}

#[cfg(test)]
mod tests {
    use super::knows;

    #[test]
    fn a_server_of_one_continent_is_not_asked_about_another() {
        let (tatras, rainier, tokyo) = ((49.2, 20.0), (46.9, -121.8), (35.7, 139.7));
        let european = "https://ovp.dresel.systems/api/interpreter";
        assert_eq!(
            [tatras, rainier, tokyo].map(|place| knows(european, place)),
            [true, false, false]
        );
        assert!(knows("https://overpass-api.de/api/interpreter", rainier));
    }
}
