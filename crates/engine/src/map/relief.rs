// SPDX-License-Identifier: GPL-3.0-or-later

// The terrain drawn as a map: coloured by elevation, lit from one
// side, with contour lines.

use std::ops::Range;

use rayon::prelude::*;

use super::{Rgb, mixed};
use crate::blur::blur;
use crate::numbers::percentile;
use crate::view::{View, pixels_per_design_unit};

// The elevation is smoothed more where the ground is even, so that the
// grid of the model does not show, and less where it has detail: the
// roughness is how far the ground is from its own blur.
const ROUGHNESS_BLUR_M: f64 = 7.4;
const ROUGHNESS_AREA_M: f64 = 52.0;
const EVEN_ROUGHNESS_M: f32 = 0.10;
const ROUGHNESS_RANGE_M: f32 = 0.32;
const DETAIL_EDGE_M: f64 = 37.0;
const DETAIL_BLUR_M: f64 = 2.8;
const EVEN_BLUR_M: f64 = 17.0;
const LEAST_BLUR_PX: f64 = 0.6;

// Percentiles are taken from every eighth pixel of every eighth row.
const SAMPLE_STEP: usize = 8;

// Heights are stretched until the steep ground has this slope; flat land
// at most this many times, and more on a map of a whole region.
const STEEP_SLOPE: f64 = 0.80;
const STEEP_PERCENT: f64 = 95.0;
const LEAST_STEEP: f64 = 1e-3;
const MOST_STRETCH: f64 = 8.0;
const MOST_STRETCH_REGION: f64 = 40.0;
const REGION_M_PER_PX: f64 = 40.0;

// The light on a pixel: from DARKEST in full shadow up.
const DARKEST: f32 = 0.30;
const LIGHT_RANGE: f32 = 1.02;
const BRIGHTEST: f32 = 1.25;
// Slopes towards the light are warmer, slopes away from it cooler.
const WARM: Rgb = [0.08, 0.03, -0.05];
const COOL: Rgb = [0.20, 0.10, -0.04];

// The colours of the ground from its lowest to its highest place, at
// least RELIEF_M apart, each at its share of the way up.
const GROUND: [(f32, Rgb); 6] = [
    (0.0, rgb(60, 76, 64)),
    (0.29, rgb(82, 98, 76)),
    (0.47, rgb(112, 119, 98)),
    (0.62, rgb(148, 146, 132)),
    (0.76, rgb(168, 165, 155)),
    (1.0, rgb(206, 202, 194)),
];
const RELIEF_M: f64 = 500.0;
// Ground steeper than this is bare rock, all of it from ROCK_RANGE_DEG on.
const ROCK: Rgb = rgb(138, 137, 135);
const ROCK_FROM_DEG: f32 = 36.0;
const ROCK_RANGE_DEG: f32 = 22.0;
const ROCK_SHARE: f32 = 0.72;

// Contour lines: the closest interval that gives at most MOST_CONTOURS of
// them, every fifth one stronger.
const CONTOUR_INTERVALS_M: [f64; 8] = [2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0];
const WIDEST_INTERVAL_M: f64 = 500.0;
const MOST_CONTOURS: f64 = 70.0;
const CONTOUR_COLOUR: Rgb = [0.05, 0.07, 0.09];
const MOST_CONTOUR: f32 = 0.8;

// Flat ground at most this high is the sea or a large lake.
const SEA_LEVEL_M: f32 = 0.3;
const SEA_SLOPE: f32 = 1e-3;
const SEA: Rgb = [0.20, 0.38, 0.47];

const fn rgb(red: u8, green: u8, blue: u8) -> Rgb {
    [
        red as f32 / 255.0,
        green as f32 / 255.0,
        blue as f32 / 255.0,
    ]
}

pub(super) struct Relief {
    pub(super) picture: Vec<Rgb>,
    // How brightly each pixel is lit, 0 to BRIGHTEST: satellite imagery
    // takes its relief from it.
    pub(super) light: Vec<f32>,
    // The elevation the picture is drawn from.
    pub(super) ground_m: Vec<f32>,
}

// The map of the terrain, given its elevation at each pixel of the frame,
// with or without contour lines.
pub(super) fn relief(
    elevation_m: &[f32],
    view: &View,
    sun_deg: (f64, f64),
    with_contours: bool,
) -> Relief {
    let width = view.size.width as usize;
    let ground = smoothed(elevation_m, view);
    let slope = slopes(&ground, width, view.pixels_per_m as f32);
    let sample = |values: &mut dyn Iterator<Item = f32>| -> Vec<f64> {
        values
            .enumerate()
            .filter(|(at, _)| {
                (at / width).is_multiple_of(SAMPLE_STEP) && (at % width).is_multiple_of(SAMPLE_STEP)
            })
            .map(|(_, value)| f64::from(value))
            .collect()
    };
    let steep = percentile(
        &sample(&mut slope.iter().map(|(x, y)| x.hypot(*y))),
        STEEP_PERCENT,
    );
    let heights = sample(&mut ground.iter().copied());
    let (low, high) = (percentile(&heights, 1.0), percentile(&heights, 99.0));
    let most_stretch = if 1.0 / view.pixels_per_m < REGION_M_PER_PX {
        MOST_STRETCH
    } else {
        MOST_STRETCH_REGION
    };
    let look = Look {
        stretch: (STEEP_SLOPE / steep.max(LEAST_STEEP)).clamp(1.0, most_stretch) as f32,
        low_m: low as f32,
        range_m: (high - low).max(RELIEF_M) as f32,
        contours: with_contours.then(|| Contours::new(high - low, view)),
        lamps: lamps(sun_deg),
    };
    let (picture, light) = elevation_m
        .par_iter()
        .zip(&ground)
        .zip(&slope)
        .map(|((&raw, &ground), &slope)| look.pixel(raw, ground, slope))
        .unzip();
    Relief {
        picture,
        light,
        ground_m: ground,
    }
}

fn smoothed(elevation_m: &[f32], view: &View) -> Vec<f32> {
    let blurred = |values: &[f32], metres: f64| {
        let pixels = (metres * view.pixels_per_m).max(LEAST_BLUR_PX);
        blur(values, view.size.width as usize, pixels)
    };
    let near = blurred(elevation_m, ROUGHNESS_BLUR_M);
    let off: Vec<f32> = elevation_m
        .par_iter()
        .zip(&near)
        .map(|(raw, near)| (raw - near).abs())
        .collect();
    let detail: Vec<f32> = blurred(&off, ROUGHNESS_AREA_M)
        .par_iter()
        .map(|rough| ((rough - EVEN_ROUGHNESS_M) / ROUGHNESS_RANGE_M).clamp(0.0, 1.0))
        .collect();
    let detail = blurred(&detail, DETAIL_EDGE_M);
    let fine = blurred(elevation_m, DETAIL_BLUR_M);
    let even = blurred(elevation_m, EVEN_BLUR_M);
    detail
        .par_iter()
        .zip(&fine)
        .zip(&even)
        .map(|((detail, fine), even)| detail * fine + (1.0 - detail) * even)
        .collect()
}

// The rise of the ground to the east and to the south at each pixel.
fn slopes(ground: &[f32], width: usize, pixels_per_m: f32) -> Vec<(f32, f32)> {
    let height = ground.len() / width;
    let between = |range: Range<usize>, step: usize| {
        (ground[range.end] - ground[range.start]) * pixels_per_m
            / ((range.end - range.start) / step) as f32
    };
    (0..ground.len())
        .into_par_iter()
        .map(|at| {
            let (x, y) = (at % width, at / width);
            let left = if x > 0 { at - 1 } else { at };
            let right = if x + 1 < width { at + 1 } else { at };
            let above = if y > 0 { at - width } else { at };
            let below = if y + 1 < height { at + width } else { at };
            (between(left..right, 1), between(above..below, width))
        })
        .collect()
}

// What the colours of one frame depend on.
struct Look {
    stretch: f32,
    low_m: f32,
    range_m: f32,
    contours: Option<Contours>,
    // Where each lamp stands (degrees from north and above the ground) and
    // its share of the light.
    lamps: [(f32, f32, f32); 3],
}

// The sun, and two weaker lamps on both sides of it that fill the shadows.
fn lamps((azimuth, altitude): (f64, f64)) -> [(f32, f32, f32); 3] {
    let (azimuth, altitude) = (azimuth as f32, altitude as f32);
    [
        (azimuth, altitude, 0.58),
        (azimuth - 45.0, (altitude - 8.0).max(12.0), 0.24),
        (azimuth + 45.0, (altitude + 10.0).min(75.0), 0.18),
    ]
}

impl Look {
    // The colour of a pixel and how brightly it is lit.
    fn pixel(&self, raw_m: f32, ground_m: f32, (east, south): (f32, f32)) -> (Rgb, f32) {
        let slope = east.hypot(south);
        let up = ((ground_m - self.low_m) / self.range_m).clamp(0.0, 1.0);
        let rock = ((slope.atan().to_degrees() - ROCK_FROM_DEG) / ROCK_RANGE_DEG).clamp(0.0, 1.0);
        let colour = mixed(ground_colour(up), ROCK, rock * ROCK_SHARE);

        let (lit, even) = self.lit(east, south);
        let warm = ((lit - even) / (1.0 - even)).clamp(0.0, 1.0);
        let cool = ((even - lit) / even).clamp(0.0, 1.0);
        let light = (DARKEST + LIGHT_RANGE * lit).clamp(0.0, BRIGHTEST);
        let lit_colour: Rgb = std::array::from_fn(|of| {
            colour[of] * light * (1.0 + warm * WARM[of]) * (1.0 - cool * COOL[of])
        });
        if raw_m <= SEA_LEVEL_M && slope < SEA_SLOPE {
            return (SEA, light);
        }
        let Some(contours) = &self.contours else {
            return (lit_colour, light);
        };
        let contour = contours.share(ground_m, slope);
        (mixed(lit_colour, CONTOUR_COLOUR, contour), light)
    }

    // How much light falls on a slope, and on even ground.
    fn lit(&self, east: f32, south: f32) -> (f32, f32) {
        let (east, south) = (east * self.stretch, south * self.stretch);
        let length = (east * east + south * south + 1.0).sqrt();
        self.lamps
            .iter()
            .fold((0.0, 0.0), |(lit, even), &(azimuth, altitude, share)| {
                let (azimuth, altitude) = (azimuth.to_radians(), altitude.to_radians());
                let across = south * azimuth.cos() - east * azimuth.sin();
                let on_slope = (across * altitude.cos() + altitude.sin()) / length;
                (
                    lit + share * on_slope.clamp(0.0, 1.0),
                    even + share * altitude.sin(),
                )
            })
    }
}

fn ground_colour(up: f32) -> Rgb {
    let above = GROUND
        .partition_point(|(from, _)| *from <= up)
        .clamp(1, GROUND.len() - 1);
    let ((from, low), (to, high)) = (GROUND[above - 1], GROUND[above]);
    mixed(low, high, (up - from) / (to - from))
}

// Contour lines drawn from the elevation and the slope alone: how near the
// pixel is to a whole interval, in pixels along the slope.
struct Contours {
    interval_m: f32,
    m_per_px: f32,
    width_px: f32,
    strong_width_px: f32,
}

// A contour line: its colour over the map, and the slope below which its
// lines lie so far apart that they are not drawn.
const LINE_SHARE: f32 = 0.30;
const STRONG_LINE_SHARE: f32 = 0.36;
const FARTHEST_LINES_PX: f32 = 4000.0;

impl Contours {
    fn new(range_m: f64, view: &View) -> Self {
        let interval_m = CONTOUR_INTERVALS_M
            .into_iter()
            .find(|interval| range_m / interval <= MOST_CONTOURS)
            .unwrap_or(WIDEST_INTERVAL_M);
        let scale = pixels_per_design_unit(view.size) as f32;
        Self {
            interval_m: interval_m as f32,
            m_per_px: (1.0 / view.pixels_per_m) as f32,
            width_px: 0.45 * scale + 0.4,
            strong_width_px: 0.8 * scale + 0.5,
        }
    }

    fn share(&self, ground_m: f32, slope: f32) -> f32 {
        let rise_m = (slope * self.m_per_px).max(1e-6);
        let line = |interval_m: f32, width_px: f32| {
            let over = ground_m.rem_euclid(interval_m);
            let off_px = over.min(interval_m - over) / rise_m;
            let drawn = (0.5 + width_px / 2.0 - off_px).clamp(0.0, 1.0);
            // Lines closer than 4 px fade, and at 1.5 px they are gone.
            let apart_px = interval_m / rise_m;
            let spaced = ((apart_px - 1.5) / 2.5).clamp(0.0, 1.0);
            if apart_px < FARTHEST_LINES_PX {
                drawn * spaced
            } else {
                0.0
            }
        };
        (line(self.interval_m, self.width_px) * LINE_SHARE
            + line(5.0 * self.interval_m, self.strong_width_px) * STRONG_LINE_SHARE)
            .clamp(0.0, MOST_CONTOUR)
    }
}

#[cfg(test)]
mod tests {
    use super::{SEA, relief};
    use crate::FrameSize;
    use crate::projection::Projection;
    use crate::view::View;

    #[test]
    fn flat_ground_at_sea_level_is_water_and_higher_ground_is_not() {
        let size = FrameSize {
            width: 64,
            height: 36,
        };
        let projection = Projection::of_track(&[54.0]);
        let view = View::of_route(&[projection.point(54.0, 18.0)], projection, size);
        let all_sea = |elevation_m: f32| {
            let picture = relief(&[elevation_m; 64 * 36], &view, (315.0, 42.0), true).picture;
            picture.iter().all(|pixel| *pixel == SEA)
        };
        assert!(all_sea(0.0));
        assert!(!all_sea(5.0));
    }
}
