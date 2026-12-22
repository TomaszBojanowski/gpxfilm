// SPDX-License-Identifier: GPL-3.0-or-later

use crate::numbers::{interpolate, median, moving_average, percentile, running_sum, runs};
use crate::projection::MEAN_EARTH_RADIUS_M;

// Slower than this for at least STOP_S is standing still, and the drift
// of the GPS while standing does not count as distance.
const STOP_M_PER_S: f64 = 0.25;
const STOP_S: f64 = 60.0;
// A minute's stop has at least this long a run of points that are slow
// over both half minutes around them too.
const STEADY_S: f64 = 10.0;
// Positions are averaged over this long, as watches filter single fixes.
const SMOOTH_S: f64 = 3.0;
// The shortest time between points that is taken as the pace of a recording.
pub(crate) const SHORTEST_PACE_S: f64 = 0.5;
// The patch of ground the drift of a stop covered reaches at most this
// many times as far as nine in ten of its points.
const PATCH_REACH: f64 = 2.0;
const PATCH_PERCENT: f64 = 90.0;

// The distance in metres at each recorded point, added up the way a
// watch does: positions averaged over SMOOTH_S, and no distance where the
// speed stays under STOP_M_PER_S for at least STOP_S. A stop is a stretch
// of points slow over the minute around each of them that holds at least
// STEADY_S of points slow over both halves of that minute too, so walking
// back and forth (laps, tight switchbacks) is not a stop. A pause of the
// recording slower than STOP_M_PER_S does not count either. Without times
// (`time_s` is None) there is no speed, and every step counts.
pub(crate) fn watch_distances_m(
    latitude_deg: &[f64],
    longitude_deg: &[f64],
    time_s: Option<&[f64]>,
) -> Vec<f64> {
    let time_s = time_s.filter(|time_s| time_s.len() > 2);
    let (mut latitude, mut longitude) = (latitude_deg.to_vec(), longitude_deg.to_vec());
    if let Some(time_s) = time_s {
        let window = (SMOOTH_S / pace_s(time_s)).round_ties_even() as usize;
        if window > 1 {
            // Averaged within each stretch of recording, never across a pause.
            let mut start = 0;
            for end in 1..=time_s.len() {
                if end == time_s.len() || time_s[end] - time_s[end - 1] > SMOOTH_S {
                    latitude.splice(
                        start..end,
                        moving_average(&latitude_deg[start..end], window),
                    );
                    longitude.splice(
                        start..end,
                        moving_average(&longitude_deg[start..end], window),
                    );
                    start = end;
                }
            }
        }
    }
    let latitude: Vec<f64> = latitude
        .iter()
        .map(|degrees| degrees.to_radians())
        .collect();
    let longitude: Vec<f64> = longitude
        .iter()
        .map(|degrees| degrees.to_radians())
        .collect();
    let mut step_m: Vec<f64> = (1..latitude.len())
        .map(|to| {
            let half_chord = ((latitude[to] - latitude[to - 1]) / 2.0).sin().powi(2)
                + latitude[to - 1].cos()
                    * latitude[to].cos()
                    * ((longitude[to] - longitude[to - 1]) / 2.0).sin().powi(2);
            2.0 * MEAN_EARTH_RADIUS_M * half_chord.clamp(0.0, 1.0).sqrt().asin()
        })
        .collect();
    if let Some(time_s) = time_s {
        let mean_latitude = latitude.iter().sum::<f64>() / latitude.len() as f64;
        let x_m: Vec<f64> = longitude
            .iter()
            .map(|radians| MEAN_EARTH_RADIUS_M * radians * mean_latitude.cos())
            .collect();
        let y_m: Vec<f64> = latitude
            .iter()
            .map(|radians| MEAN_EARTH_RADIUS_M * radians)
            .collect();
        drop_stops(&mut step_m, &x_m, &y_m, time_s);
        for (step_m, pair) in step_m.iter_mut().zip(time_s.windows(2)) {
            let pause_s = pair[1] - pair[0];
            // A pause of the recording without moving on.
            if pause_s >= STOP_S && *step_m < STOP_M_PER_S * pause_s {
                *step_m = 0.0;
            }
        }
    }
    running_sum(step_m)
}

// The typical time between the points of a recording.
pub(crate) fn pace_s(time_s: &[f64]) -> f64 {
    let between: Vec<f64> = time_s.windows(2).map(|pair| pair[1] - pair[0]).collect();
    median(&between).max(SHORTEST_PACE_S)
}

// Takes the steps made while standing still out of `step_m`.
fn drop_stops(step_m: &mut [f64], x_m: &[f64], y_m: &[f64], time_s: &[f64]) {
    let count = time_s.len();
    let (first_s, last_s) = (time_s[0], time_s[count - 1]);
    let gap_m = |from: (f64, f64), to: (f64, f64)| (to.0 - from.0).hypot(to.1 - from.1);
    // For each point: slow over the minute around it, and over both halves
    // of that minute too.
    let (mut calm, mut steady) = (Vec::with_capacity(count), Vec::with_capacity(count));
    for at in 0..count {
        let (before_s, after_s) = (
            (time_s[at] - STOP_S / 2.0).max(first_s),
            (time_s[at] + STOP_S / 2.0).min(last_s),
        );
        let place = |at_s: f64| {
            (
                interpolate(at_s, time_s, x_m),
                interpolate(at_s, time_s, y_m),
            )
        };
        let (before, here, after) = (place(before_s), (x_m[at], y_m[at]), place(after_s));
        let slow = gap_m(before, after) < STOP_M_PER_S * (after_s - before_s);
        calm.push(slow);
        steady.push(
            slow && gap_m(before, here) <= STOP_M_PER_S * (time_s[at] - before_s)
                && gap_m(here, after) <= STOP_M_PER_S * (after_s - time_s[at]),
        );
    }
    // A jump to a point: after a pause the next stop is somewhere else.
    let jump_to: Vec<bool> = std::iter::once(false)
        .chain(step_m.iter().map(|step| *step > STOP_M_PER_S * STOP_S))
        .collect();
    for (calm_start, calm_end, is_calm) in runs(&calm) {
        if !is_calm {
            continue;
        }
        let mut bounds = vec![calm_start];
        bounds.extend((calm_start + 1..calm_end).filter(|&at| jump_to[at]));
        bounds.push(calm_end);
        for pair in bounds.windows(2) {
            let (mut start, mut end) = (pair[0], pair[1]);
            let long_steady = runs(&steady[start..end])
                .into_iter()
                .any(|(from, to, is_steady)| {
                    is_steady && time_s[start + to - 1] - time_s[start + from] >= STEADY_S
                });
            if !long_steady {
                continue;
            }
            let centre = (median(&x_m[start..end]), median(&y_m[start..end]));
            let off_m: Vec<f64> = (start..end)
                .map(|at| gap_m((x_m[at], y_m[at]), centre))
                .collect();
            let farthest = off_m.iter().copied().fold(0.0, f64::max);
            let patch_m = farthest.min(PATCH_REACH * percentile(&off_m, PATCH_PERCENT));
            // The first and the last half minute of the stop.
            while start > 0
                && !jump_to[start]
                && gap_m((x_m[start - 1], y_m[start - 1]), centre) <= patch_m
            {
                start -= 1;
            }
            while end < count && !jump_to[end] && gap_m((x_m[end], y_m[end]), centre) <= patch_m {
                end += 1;
            }
            step_m[start..end - 1].fill(0.0);
        }
    }
}
