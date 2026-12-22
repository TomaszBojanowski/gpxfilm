// SPDX-License-Identifier: GPL-3.0-or-later

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

// The radius of the Mercator map, and the mean radius of the Earth for
// distances along the ground.
pub(crate) const EARTH_RADIUS_M: f64 = 6_378_137.0;
pub(crate) const MEAN_EARTH_RADIUS_M: f64 = 6_371_008.8;

// A place on the map of one track, in metres to the east and to the south
// of a point that is the same for the whole track.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MapPoint {
    pub(crate) east_m: f64,
    pub(crate) south_m: f64,
}

impl MapPoint {
    pub(crate) fn distance_m(self, other: MapPoint) -> f64 {
        (other.east_m - self.east_m).hypot(other.south_m - self.south_m)
    }

    pub(crate) fn half_way(self, other: MapPoint) -> MapPoint {
        MapPoint {
            east_m: f64::midpoint(self.east_m, other.east_m),
            south_m: f64::midpoint(self.south_m, other.south_m),
        }
    }
}

// The Mercator map of one track, true to scale at the middle latitude of
// the track, so that a metre on the map is a metre on the ground there.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Projection {
    // Metres on the map for a radian of longitude.
    radius_m: f64,
}

impl Projection {
    pub(crate) fn of_track(latitude_deg: &[f64]) -> Self {
        let (south, north) = latitude_deg
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
                (low.min(*v), high.max(*v))
            });
        Self {
            radius_m: EARTH_RADIUS_M * f64::midpoint(south, north).to_radians().cos(),
        }
    }

    pub(crate) fn point(self, latitude_deg: f64, longitude_deg: f64) -> MapPoint {
        MapPoint {
            east_m: self.radius_m * longitude_deg.to_radians(),
            south_m: -self.radius_m * (FRAC_PI_4 + latitude_deg.to_radians() / 2.0).tan().ln(),
        }
    }

    // The latitude and the longitude of a point, in degrees.
    pub(crate) fn position_deg(self, point: MapPoint) -> (f64, f64) {
        let latitude = 2.0 * (-point.south_m / self.radius_m).exp().atan() - FRAC_PI_2;
        (
            latitude.to_degrees(),
            (point.east_m / self.radius_m).to_degrees(),
        )
    }

    // The length of the equator of the map: the side of the square that
    // holds the whole world.
    pub(crate) fn world_m(self) -> f64 {
        TAU * self.radius_m
    }
}
