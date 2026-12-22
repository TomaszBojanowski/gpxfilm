// SPDX-License-Identifier: GPL-3.0-or-later

use crate::Track;
use crate::map::{Country, corners};
use crate::projection::MapPoint;
use crate::timeline::smooth;
use crate::view::{View, pixels_per_design_unit};

// The country fits a box of this size, this far to the right of the middle
// of the frame, beside the title. In design units.
const COUNTRY_BOX: (f64, f64) = (1040.0, 900.0);
const COUNTRY_ASIDE: f64 = 340.0;
// A route on the open sea is looked at from a map this many times smaller.
const FROM_SEA: f64 = 256.0;
// The map of a route must be at least this many times larger than that of
// its country to be worth a flight.
const LEAST_FLIGHT: f64 = 4.0;

// The camera of the intro: from the whole country down to the route.
pub(in crate::scene) struct Camera {
    pub(super) route: View,
    pub(super) country: View,
    pub(super) start: MapPoint,
    // Where the middle of the map of the route lies over the country, in
    // pixels from the middle of the frame.
    aside_px: (f64, f64),
}

impl Camera {
    // None when the route takes up too much of its country for a flight.
    pub(in crate::scene) fn new(
        track: &Track,
        route: &View,
        country: Option<&Country>,
    ) -> Option<Self> {
        let k = pixels_per_design_unit(route.size);
        let start = track.line[0];
        let (middle, scale) = match country {
            Some(country) => {
                let (from, to) = corners(country.main_rings(track.projection).iter().flatten());
                let scale = (COUNTRY_BOX.0 * k / (to.east_m - from.east_m))
                    .min(COUNTRY_BOX.1 * k / (to.south_m - from.south_m));
                (from.half_way(to), scale)
            }
            None => (start, route.pixels_per_m / FROM_SEA),
        };
        if route.pixels_per_m / scale < LEAST_FLIGHT {
            return None;
        }
        let middle = MapPoint {
            east_m: middle.east_m - COUNTRY_ASIDE * k / scale,
            ..middle
        };
        let country = View::around(middle, scale, track.projection, route.size);
        let (x, y) = country.pixel(route.middle());
        let half = |side: u32| f64::from(side) / 2.0;
        Some(Self {
            route: *route,
            country,
            start,
            aside_px: (x - half(route.size.width), y - half(route.size.height)),
        })
    }

    // How many times closer a view is than that of the country.
    pub(super) fn zoom(&self, view: &View) -> f64 {
        view.pixels_per_m / self.country.pixels_per_m
    }

    // What the camera sees on its way, from 0 over the country to 1 over
    // the route. The scale grows evenly in powers, and the route slides to
    // the middle of the frame all the way.
    pub(super) fn view(&self, way: f64) -> View {
        let scale = self.country.pixels_per_m * self.zoom(&self.route).powf(way);
        let aside = (1.0 - smooth(way)) / scale;
        let route = self.route.middle();
        let middle = MapPoint {
            east_m: route.east_m - self.aside_px.0 * aside,
            south_m: route.south_m - self.aside_px.1 * aside,
        };
        View::around(middle, scale, self.route.projection, self.route.size)
    }
}
