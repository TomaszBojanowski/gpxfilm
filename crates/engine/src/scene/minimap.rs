// SPDX-License-Identifier: GPL-3.0-or-later

use tiny_skia::Pixmap;

use crate::Track;
use crate::map::{Country, corners};
use crate::projection::MapPoint;
use crate::sprite::{WHITE, disc, fill, line_path, stroke};

// In design units: the side of the picture, and of the country on it.
pub(super) const SIDE: f64 = 128.0;
const COUNTRY_SIDE: f64 = 112.0;
const BORDER_WIDTH: f64 = 1.4;
const PLACE_RADIUS: f64 = 6.5;
const PLACE_OUTLINE: f64 = 2.0;

const LAND: [u8; 4] = [255, 255, 255, 62];
const BORDER: [u8; 4] = [255, 255, 255, 225];

// The outline of the country with a mark where the route starts.
pub(super) fn draw(
    picture: &mut Pixmap,
    track: &Track,
    country: &Country,
    [red, green, blue]: [u8; 3],
    scale: f64,
) {
    let rings = country.main_rings(track.projection);
    let (from, to) = corners(rings.iter().flatten());
    let units_per_m = COUNTRY_SIDE / (to.east_m - from.east_m).max(to.south_m - from.south_m);
    let middle = from.half_way(to);
    let at = |point: &MapPoint| {
        (
            (SIDE / 2.0 + (point.east_m - middle.east_m) * units_per_m) * scale,
            (SIDE / 2.0 + (point.south_m - middle.south_m) * units_per_m) * scale,
        )
    };
    for ring in &rings {
        let corners: Vec<(f64, f64)> = ring.iter().map(at).collect();
        if let Some(border) = line_path(&corners, true) {
            fill(picture, &border, LAND);
            stroke(picture, &border, BORDER_WIDTH * scale, BORDER);
        }
    }
    let outline = Some((PLACE_OUTLINE * scale, WHITE));
    disc(
        picture,
        at(&track.line[0]),
        PLACE_RADIUS * scale,
        [red, green, blue, u8::MAX],
        outline,
    );
}
