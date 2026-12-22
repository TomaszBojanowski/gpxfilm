// SPDX-License-Identifier: GPL-3.0-or-later

use super::line::at_vertices;
use crate::numbers::{interpolate, moving_average};

// Gaps in the heart rate up to this long are filled, longer ones stay
// empty: in seconds, or in metres along a track without times.
const LONGEST_GAP_S: f64 = 60.0;
const LONGEST_GAP_M: f64 = 200.0;
// A file is taken to have a heart rate when at least this share of its
// points has a reading,
const READINGS_SHARE: f64 = 0.2;
// and the heart rate is shown when it covers at least this share of the route.
const ROUTE_SHARE: f64 = 0.2;

// The readings are averaged over this many points.
const SMOOTH_POINTS: usize = 9;

// The heart rate at each vertex of the line, NaN where a gap has none;
// None when the file has too few readings, and an error when they cover
// too little of the route to be shown. `along` says how far each point is:
// its time in seconds (`timed`), or its distance in metres. `line_step_m`
// are the lengths of the line between its vertices.
pub(crate) fn at_line(
    heart_rate_bpm: &[Option<f64>],
    along: &[f64],
    timed: bool,
    vertices: &[usize],
    line_step_m: &[f64],
) -> Result<Option<Vec<f64>>, Sparse> {
    let readings: Vec<usize> = (0..heart_rate_bpm.len())
        .filter(|&at| heart_rate_bpm[at].is_some())
        .collect();
    if (readings.len() as f64) < READINGS_SHARE * heart_rate_bpm.len() as f64 {
        return Ok(None);
    }
    let (at, bpm): (Vec<f64>, Vec<f64>) = heart_rate_bpm
        .iter()
        .enumerate()
        .filter_map(|(at, bpm)| Some((along[at], (*bpm)?)))
        .unzip();
    let longest_gap = if timed { LONGEST_GAP_S } else { LONGEST_GAP_M };
    let mut known: Vec<bool> = heart_rate_bpm.iter().map(Option::is_some).collect();
    let (first, last) = (readings[0], readings[readings.len() - 1]);
    for pair in readings.windows(2) {
        if along[pair[1]] - along[pair[0]] <= longest_gap {
            known[pair[0]..pair[1]].fill(true);
        }
    }
    if along[first] - along[0] <= longest_gap {
        known[..first].fill(true);
    }
    if along[along.len() - 1] - along[last] <= longest_gap {
        known[last..].fill(true);
    }
    // A reading between two long gaps colours nothing.
    let known: Vec<bool> = (0..known.len())
        .map(|at| known[at] && (at > 0 && known[at - 1] || at + 1 < known.len() && known[at + 1]))
        .collect();
    // Averaged over the points that have a value.
    let value = |point: usize| {
        if known[point] {
            interpolate(along[point], &at, &bpm)
        } else {
            0.0
        }
    };
    let values: Vec<f64> = (0..known.len()).map(value).collect();
    let weights: Vec<f64> = known
        .iter()
        .map(|known| f64::from(u8::from(*known)))
        .collect();
    let smooth: Vec<f64> = moving_average(&values, SMOOTH_POINTS)
        .iter()
        .zip(moving_average(&weights, SMOOTH_POINTS))
        .zip(&known)
        .map(|((sum, weight), known)| if *known { sum / weight } else { f64::NAN })
        .collect();
    let at_line = at_vertices(&smooth, vertices);
    let covered: f64 = line_step_m
        .iter()
        .zip(at_line.windows(2))
        .filter(|(_, pair)| pair[0].is_finite() && pair[1].is_finite())
        .map(|(step, _)| step)
        .sum();
    if covered < ROUTE_SHARE * line_step_m.iter().sum::<f64>() {
        return Err(Sparse);
    }
    Ok(Some(at_line))
}

// The readings cover too little of the route.
pub(crate) struct Sparse;
