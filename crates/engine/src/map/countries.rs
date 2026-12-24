// SPDX-License-Identifier: GPL-3.0-or-later

use flate2::read::GzDecoder;
use serde::Deserialize;

use crate::Language;
use crate::projection::{MapPoint, Projection};

// The borders of the countries of the world (crates/engine/data/SOURCES.md).
const COUNTRIES: &[u8] = include_bytes!("../../data/countries.json.gz");
// A place off the coast belongs to the nearest country within this many
// degrees.
const COAST_DEG: f64 = 0.5;
// Parts of a country farther from its main one than this many times its
// size are left out (French Guiana, the Canary Islands).
const FAR: f64 = 1.2;
// The borders lie up to 4 km off the real ones.
const BORDER_OFF_DEG: f64 = 0.04;
// The map has no poles.
const NEAREST_POLE_DEG: f64 = 84.0;

#[derive(Deserialize)]
pub(crate) struct Country {
    // Its two-letter code (ISO 3166-1).
    pub(crate) code: String,
    #[serde(rename = "name_en")]
    pub(crate) name: String,
    #[serde(rename = "name_pl")]
    polish_name: String,
    // The longitude and the latitude of the place for its name on a map.
    label: (f64, f64),
    // Rings of longitudes and latitudes.
    borders: Vec<Vec<(f64, f64)>>,
    // The ring around the place asked about, or the nearest one.
    #[serde(skip)]
    home: usize,
}

// The language most people of a country name its places in, for the
// countries the film is made in most often.
const LANGUAGES: [(&str, &str); 24] = [
    ("AT", "de"),
    ("BE", "nl"),
    ("CH", "de"),
    ("CZ", "cs"),
    ("DE", "de"),
    ("DK", "da"),
    ("ES", "es"),
    ("FI", "fi"),
    ("FR", "fr"),
    ("GB", "en"),
    ("HR", "hr"),
    ("HU", "hu"),
    ("IE", "en"),
    ("IT", "it"),
    ("LI", "de"),
    ("NL", "nl"),
    ("NO", "no"),
    ("PL", "pl"),
    ("PT", "pt"),
    ("RO", "ro"),
    ("SE", "sv"),
    ("SI", "sl"),
    ("SK", "sk"),
    ("US", "en"),
];

impl Country {
    // The code of its language, when the program knows it.
    pub(crate) fn language(&self) -> Option<&'static str> {
        LANGUAGES
            .iter()
            .find(|(country, _)| *country == self.code)
            .map(|(_, language)| *language)
    }

    pub(crate) fn name_in(&self, language: Language) -> &str {
        match language {
            Language::English => &self.name,
            Language::Polish => &self.polish_name,
        }
    }

    // Whether a place lies in it, as far as its borders can tell.
    pub(super) fn is_near(&self, (latitude, longitude): (f64, f64)) -> bool {
        let east = latitude.to_radians().cos();
        // From the place, in degrees of latitude.
        let away = |(x, y): &(f64, f64)| ((x - longitude) * east, y - latitude);
        let is_close = |(from, to): (&(f64, f64), &(f64, f64))| {
            let ((x, y), (to_x, to_y)) = (away(from), away(to));
            let (across, up) = (to_x - x, to_y - y);
            let length = across.hypot(up).max(f64::MIN_POSITIVE);
            // How far along the line its nearest point lies.
            let along = (-(x * across + y * up) / length).clamp(0.0, length) / length;
            (x + along * across).hypot(y + along * up) < BORDER_OFF_DEG
        };
        self.borders.iter().any(|ring| {
            let next = ring.iter().cycle().skip(1);
            inside(ring, latitude, longitude) || ring.iter().zip(next).any(is_close)
        })
    }

    pub(crate) fn label_at(&self, projection: Projection) -> MapPoint {
        projection.point(self.label.1, self.label.0)
    }

    // Its borders on the map of a track.
    pub(crate) fn rings(&self, projection: Projection) -> Vec<Vec<MapPoint>> {
        let point = |&(longitude, latitude): &(f64, f64)| {
            let latitude = latitude.clamp(-NEAREST_POLE_DEG, NEAREST_POLE_DEG);
            projection.point(latitude, longitude)
        };
        let rings = self.borders.iter();
        rings.map(|ring| ring.iter().map(point).collect()).collect()
    }

    // The same without the parts far from the main one.
    pub(crate) fn main_rings(&self, projection: Projection) -> Vec<Vec<MapPoint>> {
        let mut rings = self.rings(projection);
        let middle = |ring: &[MapPoint]| {
            let (from, to) = corners(ring);
            from.half_way(to)
        };
        let (from, to) = corners(&rings[self.home]);
        let (home, home_size_m) = (from.half_way(to), from.distance_m(to));
        rings.retain(|ring| middle(ring).distance_m(home) < FAR * home_size_m);
        rings
    }
}

// The north-west and the south-east corner of the box around some points.
pub(crate) fn corners<'a>(points: impl IntoIterator<Item = &'a MapPoint>) -> (MapPoint, MapPoint) {
    let everywhere = |at| MapPoint {
        east_m: at,
        south_m: at,
    };
    points.into_iter().fold(
        (everywhere(f64::INFINITY), everywhere(f64::NEG_INFINITY)),
        |(from, to), point| {
            let from = MapPoint {
                east_m: from.east_m.min(point.east_m),
                south_m: from.south_m.min(point.south_m),
            };
            let to = MapPoint {
                east_m: to.east_m.max(point.east_m),
                south_m: to.south_m.max(point.south_m),
            };
            (from, to)
        },
    )
}

pub(crate) fn countries() -> Vec<Country> {
    serde_json::from_reader(GzDecoder::new(COUNTRIES))
        .expect("the borders are a part of the program")
}

// The country at a place; None on the open sea.
pub(crate) fn country_at(latitude: f64, longitude: f64) -> Option<Country> {
    let mut nearest: Option<(f64, Country)> = None;
    for mut country in countries() {
        let around_place = (0..country.borders.len())
            .find(|&at| inside(&country.borders[at], latitude, longitude));
        if let Some(home) = around_place {
            country.home = home;
            return Some(country);
        }
        let mut nearest_deg = nearest.as_ref().map_or(COAST_DEG, |(nearest, _)| *nearest);
        let mut home = None;
        for (at, ring) in country.borders.iter().enumerate() {
            if !around(ring, latitude, longitude) {
                continue;
            }
            let off_deg = ring
                .iter()
                .map(|(east, north)| {
                    ((east - longitude) * latitude.to_radians().cos()).hypot(north - latitude)
                })
                .fold(COAST_DEG, f64::min);
            if off_deg < nearest_deg {
                (nearest_deg, home) = (off_deg, Some(at));
            }
        }
        if let Some(home) = home {
            country.home = home;
            nearest = Some((nearest_deg, country));
        }
    }
    nearest.map(|(_, country)| country)
}

// Whether a place lies between the edges of a ring.
fn around(ring: &[(f64, f64)], latitude: f64, longitude: f64) -> bool {
    let between = |of: fn(&(f64, f64)) -> f64, at: f64| {
        ring.iter().any(|point| of(point) <= at) && ring.iter().any(|point| of(point) >= at)
    };
    between(|point| point.0, longitude) && between(|point| point.1, latitude)
}

// A line from the place to the east crosses the ring an odd number of
// times.
fn inside(ring: &[(f64, f64)], latitude: f64, longitude: f64) -> bool {
    let next = ring.iter().cycle().skip(1);
    ring.iter()
        .zip(next)
        .filter(|((x, y), (x2, y2))| {
            (*y > latitude) != (*y2 > latitude)
                && longitude < (x2 - x) * (latitude - y) / (y2 - y) + x
        })
        .count()
        % 2
        == 1
}

#[cfg(test)]
mod tests {
    use super::country_at;

    #[test]
    fn a_place_belongs_to_the_country_around_it_or_to_the_nearest_coast() {
        let code = |latitude, longitude| country_at(latitude, longitude).map(|found| found.code);
        assert_eq!(code(52.23, 21.01).as_deref(), Some("PL"));
        // A country of one ring inside no other, and one of many islands.
        assert_eq!(code(47.14, 9.52).as_deref(), Some("LI"));
        assert_eq!(code(21.3, -157.85).as_deref(), Some("US"));
        // Half a kilometre off the beach of Hel, and the middle of the Baltic.
        assert_eq!(code(54.595, 18.81).as_deref(), Some("PL"));
        assert_eq!(code(58.5, 20.2), None);
    }
}
