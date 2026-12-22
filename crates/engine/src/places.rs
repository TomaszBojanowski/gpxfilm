// SPDX-License-Identifier: GPL-3.0-or-later

// The named places around a route: what the film may label.

use crate::Track;
use crate::map::Feature;
use crate::projection::MapPoint;

// Longer names of attractions and viewpoints clutter the map.
const LONGEST_SIGHT_NAME: usize = 26;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceKind {
    // A point of the user: from the GPX file or the file of own labels.
    Own,
    Hut,
    Peak,
    Saddle,
    Bivouac,
    Attraction,
    Viewpoint,
    // A town, a village or a part of them; only the smaller ones name an
    // end of a route.
    Town,
    Village,
    // Names an end of the route and is never a label of its own.
    Parking,
}

impl PlaceKind {
    fn of(feature: &Feature) -> Option<Self> {
        let is = |tag, value| feature.tag(tag) == Some(value);
        Some(if is("natural", "peak") {
            Self::Peak
        } else if is("natural", "saddle") || is("mountain_pass", "yes") {
            Self::Saddle
        } else if is("tourism", "alpine_hut") {
            Self::Hut
        } else if is("tourism", "wilderness_hut") {
            Self::Bivouac
        } else if is("tourism", "viewpoint") {
            Self::Viewpoint
        } else if is("tourism", "attraction") {
            Self::Attraction
        } else if let Some(place) = feature.tag("place") {
            if ["hamlet", "village", "suburb"].contains(&place) {
                Self::Village
            } else {
                Self::Town
            }
        } else if is("amenity", "parking") {
            Self::Parking
        } else {
            return None;
        })
    }

    // Which places are labelled first, and how far from the line, in
    // metres, a place still lies on the route.
    pub(crate) fn priority(self) -> u32 {
        match self {
            Self::Own => 100,
            Self::Hut => 90,
            Self::Peak => 85,
            Self::Saddle => 80,
            Self::Bivouac => 62,
            Self::Attraction => 60,
            Self::Viewpoint => 55,
            Self::Town | Self::Village => 50,
            Self::Parking => 0,
        }
    }

    pub(crate) fn reach_m(self) -> Option<f64> {
        Some(match self {
            Self::Own => 250.0,
            Self::Hut => 130.0,
            Self::Peak | Self::Saddle => 70.0,
            Self::Bivouac => 80.0,
            Self::Attraction => 60.0,
            Self::Viewpoint => 50.0,
            Self::Town | Self::Village => 200.0,
            Self::Parking => return None,
        })
    }

    pub(crate) fn is_settlement(self) -> bool {
        matches!(self, Self::Town | Self::Village)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Place {
    pub(crate) kind: PlaceKind,
    pub(crate) name: String,
    pub(crate) point: MapPoint,
    pub(crate) elevation_m: Option<f64>,
    // The vertex of the line nearest to the place, and how far it is.
    pub(crate) vertex: usize,
    pub(crate) off_m: f64,
}

// How the names of places are chosen and changed.
pub(crate) struct Naming<'a> {
    // Codes of languages, the preferred one first.
    pub(crate) languages: &'a [String],
    // Names to change, each with its new one.
    pub(crate) renamed: &'a [(String, String)],
    // Places whose name has one of these texts in it are left out.
    pub(crate) skipped: &'a [String],
}

impl Naming<'_> {
    // The name of a feature in the first language it has one in. Of a name
    // in two languages ("Cima Tosa - Tosa") the shorter one.
    pub(crate) fn name(&self, feature: &Feature) -> Option<String> {
        let translated = self
            .languages
            .iter()
            .find_map(|language| feature.tag(&format!("name:{language}")));
        if let Some(name) = translated.filter(|name| !name.is_empty()) {
            return Some(name.to_owned());
        }
        feature
            .tag("name")
            .filter(|name| !name.is_empty())?
            .split(" - ")
            .flat_map(|name| name.split(" / "))
            .min_by_key(|name| name.chars().count())
            .map(str::to_owned)
    }

    // The name the film shows; None when there is none or it is skipped.
    pub(crate) fn shown_name(&self, feature: &Feature) -> Option<String> {
        self.name(feature)
            .filter(|name| !self.is_skipped(name))
            .map(|name| self.renamed(name))
    }

    fn is_skipped(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        self.skipped
            .iter()
            .any(|text| name.contains(&text.to_lowercase()))
    }

    fn renamed(&self, name: String) -> String {
        match self.renamed.iter().rev().find(|(old, _)| *old == name) {
            Some((_, new)) => new.clone(),
            None => name,
        }
    }
}

// The named places of a frame: those of the user first, then those of
// OpenStreetMap.
pub(crate) fn places(
    track: &Track,
    own: &[(String, MapPoint)],
    features: &[Feature],
    naming: &Naming,
) -> Vec<Place> {
    let place = |kind, name, point: MapPoint, elevation_m| {
        let (vertex, off_m) = nearest(&track.line, point);
        Place {
            kind,
            name,
            point,
            elevation_m,
            vertex,
            off_m,
        }
    };
    let waypoints = track.waypoints.iter().map(|waypoint| {
        let point = track
            .projection
            .point(waypoint.latitude_deg, waypoint.longitude_deg);
        (waypoint.name.clone(), point)
    });
    let mut found: Vec<Place> = waypoints
        .chain(own.iter().cloned())
        .map(|(name, point)| place(PlaceKind::Own, name, point, None))
        .collect();
    for feature in features {
        let Some((kind, name)) = PlaceKind::of(feature).zip(naming.shown_name(feature)) else {
            continue;
        };
        let is_sight = matches!(kind, PlaceKind::Attraction | PlaceKind::Viewpoint);
        if is_sight && name.chars().count() > LONGEST_SIGHT_NAME {
            continue;
        }
        if let Some((latitude, longitude)) = feature.position_deg() {
            let point = track.projection.point(latitude, longitude);
            found.push(place(kind, name, point, feature.elevation_m()));
        }
    }
    found
}

fn nearest(line: &[MapPoint], place: MapPoint) -> (usize, f64) {
    line.iter()
        .map(|point| point.distance_m(place))
        .enumerate()
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .expect("a track has a line")
}

// What may name an end of a route, the kinds to look for first, each with
// how far from the end it may lie in metres.
const END_KINDS: [(&[PlaceKind], f64); 3] = [
    (&[PlaceKind::Hut], 300.0),
    (&[PlaceKind::Peak], 100.0),
    (
        &[
            PlaceKind::Saddle,
            PlaceKind::Parking,
            PlaceKind::Village,
            PlaceKind::Viewpoint,
            PlaceKind::Bivouac,
        ],
        200.0,
    ),
];

// The place that names an end of the route, unless it has the name `taken`.
fn end_place<'a>(places: &'a [Place], end: MapPoint, taken: Option<&str>) -> Option<&'a Place> {
    END_KINDS.iter().find_map(|(kinds, reach_m)| {
        places
            .iter()
            .filter(|place| {
                kinds.contains(&place.kind)
                    && place.point.distance_m(end) <= *reach_m
                    && taken != Some(place.name.as_str())
            })
            .min_by(|a, b| {
                let off_m = |place: &Place| place.point.distance_m(end);
                off_m(a).total_cmp(&off_m(b))
            })
    })
}

// The named place of each end of the route. The two ends never share one:
// the nearer end keeps it, and the other looks again without it.
pub(crate) fn end_places<'a>(places: &'a [Place], ends: &[MapPoint]) -> Vec<Option<&'a Place>> {
    let mut named: Vec<Option<&Place>> = ends
        .iter()
        .map(|end| end_place(places, *end, None))
        .collect();
    if let [Some(start), Some(finish)] = named[..]
        && start.name == finish.name
    {
        let nearer_start = start.point.distance_m(ends[0]) <= finish.point.distance_m(ends[1]);
        let farther = usize::from(nearer_start);
        named[farther] = end_place(places, ends[farther], Some(&start.name));
    }
    named
}
