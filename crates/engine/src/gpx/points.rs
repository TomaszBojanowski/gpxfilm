// SPDX-License-Identifier: GPL-3.0-or-later

use super::time::unix_seconds;
use super::xml::Element;
use crate::TrackKind;

// The limit of the Mercator map: nearer the poles a point cannot be drawn.
pub(crate) const MAX_LATITUDE_DEG: f64 = 85.0511;
const MAX_LONGITUDE_DEG: f64 = 180.0;
const POLE_LATITUDE_DEG: f64 = 90.0;
// The names exporters give the heart rate element: Garmin and most apps,
// COROS (also misspelled), others.
const HEART_RATE_ELEMENTS: [&str; 4] = ["hr", "heartrate", "heart_rate", "heatrate"];
// 0 and 255 mean "no reading"; anything outside this range is not a pulse.
const HEART_RATE_BPM: std::ops::RangeInclusive<f64> = 25.0..=250.0;

// A point of a track or a route as the file has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Point {
    pub(crate) latitude_deg: f64,
    pub(crate) longitude_deg: f64,
    pub(crate) elevation_m: Option<f64>,
    // Seconds since 1970-01-01 UTC.
    pub(crate) time_s: Option<f64>,
    pub(crate) heart_rate_bpm: Option<f64>,
}

// A place with a name of its own in the file (<wpt>).
#[derive(Debug, Clone)]
pub(crate) struct Waypoint {
    pub(crate) name: String,
    pub(crate) latitude_deg: f64,
    pub(crate) longitude_deg: f64,
}

// One <trk> or <rte> of a file with its usable points.
#[derive(Debug)]
pub(crate) struct Recorded {
    pub(crate) name: Option<String>,
    pub(crate) points: Vec<Point>,
}

// What a GPX document holds. Tracks win over routes: a file with both is
// read as its tracks.
#[derive(Debug)]
pub(crate) struct Contents {
    pub(crate) kind: TrackKind,
    pub(crate) recorded: Vec<Recorded>,
    pub(crate) metadata_name: Option<String>,
    // Points left out, of tracks, routes and waypoints together: without
    // usable coordinates, and beyond the map.
    pub(crate) unusable: usize,
    pub(crate) beyond_map: usize,
    // The same for the points of tracks and routes alone.
    pub(crate) unusable_in_tracks: usize,
    pub(crate) beyond_map_in_tracks: usize,
    pub(crate) has_track_element: bool,
    pub(crate) waypoints: Vec<Waypoint>,
}

pub(crate) fn contents(gpx: &Element) -> Contents {
    let mut found = Contents {
        kind: TrackKind::Track,
        recorded: Vec::new(),
        metadata_name: gpx
            .children
            .iter()
            .find(|child| child.name == "metadata")
            .and_then(child_name),
        unusable: 0,
        beyond_map: 0,
        unusable_in_tracks: 0,
        beyond_map_in_tracks: 0,
        has_track_element: gpx.children.iter().any(|child| child.name == "trk"),
        waypoints: Vec::new(),
    };
    let (mut tracks, mut routes) = (Vec::new(), Vec::new());
    for element in gpx.with_descendants() {
        match element.name.as_str() {
            "wpt" => match position(element) {
                Ok((latitude_deg, longitude_deg)) => {
                    found
                        .waypoints
                        .extend(child_name(element).map(|name| Waypoint {
                            name,
                            latitude_deg,
                            longitude_deg,
                        }));
                }
                Err(Unusable::BeyondMap) => found.beyond_map += 1,
                Err(Unusable::NoPosition) => found.unusable += 1,
            },
            "trk" => tracks.extend(recorded(element, TrackKind::Track, &mut found)),
            "rte" => routes.extend(recorded(element, TrackKind::Route, &mut found)),
            _ => {}
        }
    }
    if tracks.is_empty() {
        (found.kind, found.recorded) = (TrackKind::Route, routes);
    } else {
        found.recorded = tracks;
    }
    found
}

// The usable points of a track or route; None when it has none.
fn recorded(element: &Element, kind: TrackKind, found: &mut Contents) -> Option<Recorded> {
    let point_name = if kind == TrackKind::Track {
        "trkpt"
    } else {
        "rtept"
    };
    let mut points = Vec::new();
    for point in element
        .with_descendants()
        .into_iter()
        .filter(|inner| inner.name == point_name)
    {
        match position(point) {
            Err(Unusable::BeyondMap) => {
                found.beyond_map += 1;
                found.beyond_map_in_tracks += 1;
            }
            Err(Unusable::NoPosition) => {
                found.unusable += 1;
                found.unusable_in_tracks += 1;
            }
            Ok((latitude_deg, longitude_deg)) if kind == TrackKind::Track => points.push(Point {
                latitude_deg,
                longitude_deg,
                elevation_m: elevation(point),
                time_s: child_text(point, "time").and_then(unix_seconds),
                heart_rate_bpm: heart_rate(point),
            }),
            Ok((latitude_deg, longitude_deg)) => {
                // The time of a route point is when it was planned, not passed.
                points.push(Point {
                    latitude_deg,
                    longitude_deg,
                    elevation_m: elevation(point),
                    time_s: None,
                    heart_rate_bpm: heart_rate(point),
                });
                // Garmin BaseCamp: the road to the next via point.
                for road in point
                    .with_descendants()
                    .into_iter()
                    .filter(|inner| inner.name == "rpt")
                {
                    if let Ok((latitude_deg, longitude_deg)) = position(road) {
                        points.push(Point {
                            latitude_deg,
                            longitude_deg,
                            elevation_m: None,
                            time_s: None,
                            heart_rate_bpm: None,
                        });
                    }
                }
            }
        }
    }
    (!points.is_empty()).then(|| Recorded {
        name: child_name(element),
        points,
    })
}

enum Unusable {
    // The coordinates are missing, not numbers or impossible; 0, 0 is a
    // GPS glitch.
    NoPosition,
    // A real position nearer a pole than the map reaches.
    BeyondMap,
}

fn position(point: &Element) -> Result<(f64, f64), Unusable> {
    let degrees = |name: &str| {
        point
            .attribute(name)
            .and_then(|text| text.trim().parse::<f64>().ok())
    };
    let (latitude_deg, longitude_deg) = (degrees("lat"), degrees("lon"));
    let usable = latitude_deg
        .zip(longitude_deg)
        .filter(|&(latitude_deg, longitude_deg)| {
            let on_the_map =
                latitude_deg.abs() <= MAX_LATITUDE_DEG && longitude_deg.abs() <= MAX_LONGITUDE_DEG;
            let null_island = latitude_deg == 0.0 && longitude_deg == 0.0;
            on_the_map && !null_island
        });
    let near_a_pole = latitude_deg.is_some_and(|latitude_deg| {
        latitude_deg.abs() > MAX_LATITUDE_DEG && latitude_deg.abs() <= POLE_LATITUDE_DEG
    });
    usable.ok_or(if near_a_pole {
        Unusable::BeyondMap
    } else {
        Unusable::NoPosition
    })
}

// The last <ele> that is a number counts.
fn elevation(point: &Element) -> Option<f64> {
    let metres = |child: &Element| {
        child
            .text
            .trim()
            .parse()
            .ok()
            .filter(|_| child.name == "ele")
    };
    point.children.iter().filter_map(metres).next_back()
}

fn child_text<'a>(element: &'a Element, name: &str) -> Option<&'a str> {
    // The last one counts when an element is given twice.
    element
        .children
        .iter()
        .rev()
        .find(|child| child.name == name && !child.text.is_empty())
        .map(|child| child.text.as_str())
}

fn child_name(element: &Element) -> Option<String> {
    let named = |child: &&Element| child.name == "name" && !child.text.trim().is_empty();
    element
        .children
        .iter()
        .find(named)
        .map(|child| child.text.trim().to_owned())
}

// The heart rate from the extensions of a point, whatever the exporter
// called the element; None when it is missing or not a pulse.
fn heart_rate(point: &Element) -> Option<f64> {
    let is_heart_rate = |inner: &&Element| {
        HEART_RATE_ELEMENTS.contains(&inner.name.to_lowercase().as_str()) && !inner.text.is_empty()
    };
    let reading = point.with_descendants().into_iter().find(is_heart_rate)?;
    reading
        .text
        .trim()
        .parse()
        .ok()
        .filter(|bpm| HEART_RATE_BPM.contains(bpm))
}
