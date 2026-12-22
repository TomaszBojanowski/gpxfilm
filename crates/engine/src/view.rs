// SPDX-License-Identifier: GPL-3.0-or-later

use crate::FrameSize;
use crate::projection::{MapPoint, Projection};

// The layout of a frame is measured in design units: the frame is 1920 of
// them wide, whatever its size in pixels.
const DESIGN_WIDTH: f64 = 1920.0;
// The part of the frame the route is fitted into. The left of the frame
// is for the title, the counters and the profile.
// Its left, top, right and bottom edge.
pub(crate) const ROUTE_BOX: (f64, f64, f64, f64) = (790.0, 130.0, 1800.0, 950.0);
// A short route is not blown up beyond this scale.
const MAX_DESIGN_UNITS_PER_M: f64 = 1.2;

pub(crate) fn pixels_per_design_unit(size: FrameSize) -> f64 {
    f64::from(size.width) / DESIGN_WIDTH
}

// The piece of the map a frame shows.
#[derive(Debug, Clone, Copy)]
pub(crate) struct View {
    pub(crate) size: FrameSize,
    pub(crate) projection: Projection,
    pub(crate) pixels_per_m: f64,
    // Where the point at 0 m east and 0 m south lies, in pixels.
    origin_px: (f64, f64),
}

impl View {
    // The route as large as fits the route box, in its middle.
    pub(crate) fn of_route(route: &[MapPoint], projection: Projection, size: FrameSize) -> Self {
        let span = |of: fn(&MapPoint) -> f64| {
            route
                .iter()
                .map(of)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
                    (low.min(v), high.max(v))
                })
        };
        let ((west, east), (north, south)) = (span(|p| p.east_m), span(|p| p.south_m));
        // A route a metre across at most is drawn at the largest scale.
        let units_per_m = ((ROUTE_BOX.2 - ROUTE_BOX.0) / (east - west).max(1.0))
            .min((ROUTE_BOX.3 - ROUTE_BOX.1) / (south - north).max(1.0))
            .min(MAX_DESIGN_UNITS_PER_M);
        let left =
            f64::midpoint(ROUTE_BOX.0, ROUTE_BOX.2) - units_per_m * f64::midpoint(west, east);
        let top =
            f64::midpoint(ROUTE_BOX.1, ROUTE_BOX.3) - units_per_m * f64::midpoint(north, south);
        let pixels = pixels_per_design_unit(size);
        Self {
            size,
            projection,
            pixels_per_m: units_per_m * pixels,
            origin_px: (left * pixels, top * pixels),
        }
    }

    // A view at a given scale with `middle` in the middle of the frame.
    pub(crate) fn around(
        middle: MapPoint,
        pixels_per_m: f64,
        projection: Projection,
        size: FrameSize,
    ) -> Self {
        Self {
            size,
            projection,
            pixels_per_m,
            origin_px: (
                f64::from(size.width) / 2.0 - pixels_per_m * middle.east_m,
                f64::from(size.height) / 2.0 - pixels_per_m * middle.south_m,
            ),
        }
    }

    // The same view with a margin of `across` pixels on the left and on the
    // right, and of `down` above and below.
    pub(crate) fn with_margin(&self, (across, down): (u32, u32)) -> Self {
        Self {
            size: FrameSize {
                width: self.size.width + 2 * across,
                height: self.size.height + 2 * down,
            },
            origin_px: (
                self.origin_px.0 + f64::from(across),
                self.origin_px.1 + f64::from(down),
            ),
            ..*self
        }
    }

    pub(crate) fn middle(&self) -> MapPoint {
        self.point(
            f64::from(self.size.width) / 2.0,
            f64::from(self.size.height) / 2.0,
        )
    }

    // Where a point of the map lies in the frame, in pixels.
    pub(crate) fn pixel(&self, point: MapPoint) -> (f64, f64) {
        (
            self.origin_px.0 + self.pixels_per_m * point.east_m,
            self.origin_px.1 + self.pixels_per_m * point.south_m,
        )
    }

    // The point of the map at a place of the frame given in pixels.
    pub(crate) fn point(&self, x_px: f64, y_px: f64) -> MapPoint {
        MapPoint {
            east_m: (x_px - self.origin_px.0) / self.pixels_per_m,
            south_m: (y_px - self.origin_px.1) / self.pixels_per_m,
        }
    }

    // The points at the top left and at the bottom right corner.
    pub(crate) fn corners(&self) -> (MapPoint, MapPoint) {
        (
            self.point(0.0, 0.0),
            self.point(f64::from(self.size.width), f64::from(self.size.height)),
        )
    }
}
