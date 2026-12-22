// SPDX-License-Identifier: GPL-3.0-or-later

// The maps the camera of the intro flies over: the terrain of a country and
// of the land around a route, with the borders of countries.

use rayon::prelude::*;
use tiny_skia::{FillRule, Mask, Path, Pixmap, Stroke, Transform};

use super::{Rgb, mixed, pixmap, relief, style, terrain};
use crate::projection::MapPoint;
use crate::sprite::line_path;
use crate::view::{View, pixels_per_design_unit};
use crate::{Error, Job, MapStyle, Network};

// Contour lines are drawn on maps closer than this.
const CONTOURS_M_PER_PX: f64 = 60.0;
// What the land outside the country loses of its light.
const OUTSIDE_SHADE: f32 = 0.5;
const BORDER: Rgb = [1.0, 1.0, 1.0];
const BORDER_OPACITY: f32 = 0.85;
// The borders of other countries next to those of the country itself.
const OTHER_BORDER: f32 = 105.0 / 255.0;
// In design units.
const BORDER_WIDTH: f64 = 2.4;
const OTHER_BORDER_WIDTH: f64 = 1.0;

// The borders of all countries, and of the parts of the one the route
// starts in; there are none of these when it starts on the sea.
pub(crate) struct Highlighted {
    pub(crate) borders: Vec<Vec<MapPoint>>,
    pub(crate) country: Vec<Vec<MapPoint>>,
}

// The terrain of a view with the country standing out by `strength`, from 0
// to 1.
pub(crate) fn overview(
    view: &View,
    (highlighted, strength): (&Highlighted, f64),
    sun_deg: (f64, f64),
    map_style: MapStyle,
    network: &Network,
    job: &Job,
) -> Result<Pixmap, Error> {
    let elevation_m = terrain::elevation_m(view, network, job)?;
    job.check()?;
    let with_contours = 1.0 / view.pixels_per_m < CONTOURS_M_PER_PX;
    let mut picture = relief::relief(&elevation_m, view, sun_deg, with_contours).picture;
    style(&mut picture, map_style);
    if strength > 0.0 {
        highlight(&mut picture, view, highlighted, strength as f32);
    }
    Ok(pixmap(&picture, view.size, |_, _| 1.0))
}

fn highlight(picture: &mut [Rgb], view: &View, highlighted: &Highlighted, strength: f32) {
    let empty = || {
        Mask::new(view.size.width, view.size.height)
            .expect("Settings::check refuses a frame with a zero side")
    };
    let (mut inside, mut border, mut other_borders) = (empty(), empty(), empty());
    let scale = pixels_per_design_unit(view.size);
    let area = |ring: &[MapPoint]| {
        let corners: Vec<(f64, f64)> = ring.iter().map(|&point| view.pixel(point)).collect();
        line_path(&corners, true)
    };
    let line = |ring: &[MapPoint], width: f64| {
        let stroke = Stroke {
            width: (width * scale).max(1.0) as f32,
            ..Stroke::default()
        };
        area(ring)?.stroke(&stroke, 1.0)
    };
    let cover = |mask: &mut Mask, path: Option<Path>| {
        if let Some(path) = path {
            mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
        }
    };
    let (from, to) = view.corners();
    let in_view = |ring: &[MapPoint]| {
        let (ring_from, ring_to) = super::corners(ring);
        ring_from.east_m <= to.east_m
            && ring_to.east_m >= from.east_m
            && ring_from.south_m <= to.south_m
            && ring_to.south_m >= from.south_m
    };
    for ring in highlighted.borders.iter().filter(|ring| in_view(ring)) {
        cover(&mut other_borders, line(ring, OTHER_BORDER_WIDTH));
    }
    for ring in &highlighted.country {
        cover(&mut inside, area(ring));
        cover(&mut border, line(ring, BORDER_WIDTH));
    }
    let everywhere = highlighted.country.is_empty();
    let share = |covered: &u8| f32::from(*covered) / 255.0;
    picture
        .par_iter_mut()
        .zip(inside.data())
        .zip(border.data())
        .zip(other_borders.data())
        .for_each(|(((pixel, inside), border), other)| {
            let inside = if everywhere { 1.0 } else { share(inside) };
            let light = 1.0 - strength * OUTSIDE_SHADE * (1.0 - inside);
            let border = share(border) + (1.0 - share(border)) * share(other) * OTHER_BORDER;
            let shaded = pixel.map(|value| value * light);
            *pixel = mixed(shaded, BORDER, border * BORDER_OPACITY * strength);
        });
}
