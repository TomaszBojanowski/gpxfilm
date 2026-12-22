// SPDX-License-Identifier: GPL-3.0-or-later

use super::distance::pace_s;
use super::line::at_vertices;
use crate::numbers::moving_average;

// The elevation is averaged over this many seconds, or this many points
// in a track without times.
const SMOOTH_S: f64 = 9.0;
const SMOOTH_POINTS: usize = 9;
const SHORTEST_WINDOW: usize = 3;
// Rises smaller than this are noise in the elevation of a file.
pub(crate) const FILE_NOISE_M: f64 = 1.25;
// The same in the terrain model.
pub(crate) const MODEL_NOISE_M: f64 = 2.5;
// And in the same model as coarse as the pixels of a frame.
pub(crate) const FRAME_NOISE_M: f64 = 5.0;

// The elevation along a track and what it climbed so far, in metres: at
// each recorded point, or at each vertex of the line.
#[derive(Debug, Clone)]
pub(crate) struct Climb {
    pub(crate) elevation_m: Vec<f64>,
    pub(crate) ascent_m: Vec<f64>,
}

impl Climb {
    // From an elevation given at every recorded point. Rises smaller than
    // `noise_m` do not count.
    pub(crate) fn new(elevation_m: &[f64], time_s: Option<&[f64]>, noise_m: f64) -> Self {
        let window = match time_s.filter(|time_s| time_s.len() > 1) {
            // An odd window, so that it is centred on its point.
            Some(time_s) => {
                SHORTEST_WINDOW.max((SMOOTH_S / pace_s(time_s)).round_ties_even() as usize | 1)
            }
            None => SMOOTH_POINTS,
        };
        let elevation_m = moving_average(elevation_m, window);
        // A rise counts once it is higher than the noise above the last
        // level counted from; a fall that large moves that level down.
        let (mut level, mut ascent) = (elevation_m[0], 0.0);
        let ascent_m = elevation_m
            .iter()
            .map(|&elevation| {
                if elevation - level > noise_m {
                    ascent += elevation - level;
                    level = elevation;
                } else if level - elevation > noise_m {
                    level = elevation;
                }
                ascent
            })
            .collect();
        Self {
            elevation_m,
            ascent_m,
        }
    }

    pub(crate) fn at(&self, vertices: &[usize]) -> Self {
        Self {
            elevation_m: at_vertices(&self.elevation_m, vertices),
            ascent_m: at_vertices(&self.ascent_m, vertices),
        }
    }

    pub(crate) fn total_m(&self) -> f64 {
        self.ascent_m[self.ascent_m.len() - 1]
    }
}
