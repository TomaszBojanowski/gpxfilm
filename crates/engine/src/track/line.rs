// SPDX-License-Identifier: GPL-3.0-or-later

use super::distance::pace_s;
use crate::numbers::{median, moving_average, runs};
use crate::projection::MapPoint;

// Positions are averaged over this many seconds, or this many points in a
// track without times, and never over more points than LONGEST_WINDOW.
const SMOOTH_S: f64 = 7.0;
const SMOOTH_POINTS: usize = 5;
const LONGEST_WINDOW: usize = 15;
// Sparse points (a planned route) or few of them are not averaged.
const SPARSE_STEP_M: f64 = 25.0;
const FEW_POINTS: usize = 20;
// A track with no more points than this has no stops looked for.
const FEW_POINTS_FOR_STOPS: usize = 40;
// The speed is measured over this long before and after each point.
const SPEED_SPAN_S: f64 = 8.0;
// Slower than this is standing still.
const MOVING_M_PER_S: f64 = 0.38;
// Moving for less than this in the middle of a stop is still the stop,
const SHORTEST_MOVE_S: f64 = 25.0;
// and standing for less than this is not a stop.
const SHORTEST_STOP_S: f64 = 45.0;
// The line takes a point of the recording about this often.
const LINE_STEP_S: f64 = 2.0;

// The line of a track: smoothed, thinned, each stop one point.
pub(crate) struct Line {
    pub(crate) points: Vec<MapPoint>,
    // For each point of the line, the recorded point it stands at; for a
    // stop the first of its points.
    pub(crate) vertices: Vec<usize>,
    // When the track came to each point of the line and when it left, in
    // seconds from the start: two times at a stop, one elsewhere. Empty
    // for a track without times.
    pub(crate) arrive_s: Vec<f64>,
    pub(crate) leave_s: Vec<f64>,
}

impl Line {
    // A point of the line for the recorded points from `start` to `end`.
    fn push(&mut self, point: MapPoint, (start, end): (usize, usize), time_s: Option<&[f64]>) {
        self.points.push(point);
        self.vertices.push(start);
        if let Some(time_s) = time_s {
            self.arrive_s.push(time_s[start]);
            self.leave_s.push(time_s[end]);
        }
    }
}

// The values of the recorded points at the vertices of the line. The last
// vertex stands for the end of the recording, also when that is a stop.
pub(crate) fn at_vertices(values: &[f64], vertices: &[usize]) -> Vec<f64> {
    let mut found: Vec<f64> = vertices.iter().map(|&at| values[at]).collect();
    if let (Some(end), Some(last)) = (found.last_mut(), values.last()) {
        *end = *last;
    }
    found
}

pub(crate) fn cleaned(recorded: &[MapPoint], time_s: Option<&[f64]>) -> Line {
    let count = recorded.len();
    let pace_s = time_s.map_or(1.0, pace_s);
    let steps: Vec<f64> = recorded
        .windows(2)
        .map(|pair| pair[0].distance_m(pair[1]))
        .collect();
    let window = if median(&steps) > SPARSE_STEP_M || count < FEW_POINTS {
        1
    } else if time_s.is_some() {
        ((SMOOTH_S / pace_s).round_ties_even() as usize | 1).clamp(1, LONGEST_WINDOW)
    } else {
        SMOOTH_POINTS
    };
    let smooth = |of: fn(&MapPoint) -> f64| {
        let values: Vec<f64> = recorded.iter().map(of).collect();
        if window > 1 {
            moving_average(&values, window)
        } else {
            values
        }
    };
    let (east_m, south_m) = (smooth(|point| point.east_m), smooth(|point| point.south_m));

    let moving = time_s.filter(|_| count > FEW_POINTS_FOR_STOPS).map_or_else(
        || vec![true; count],
        |time_s| moving(&east_m, &south_m, time_s, pace_s),
    );
    let stride = time_s.map_or(1, |_| {
        ((LINE_STEP_S / pace_s).round_ties_even() as usize).max(1)
    });
    let mut line = Line {
        points: Vec::new(),
        vertices: Vec::new(),
        arrive_s: Vec::new(),
        leave_s: Vec::new(),
    };
    let point = |at: usize| MapPoint {
        east_m: east_m[at],
        south_m: south_m[at],
    };
    for (start, end, is_moving) in runs(&moving) {
        if is_moving {
            for at in (start..end).step_by(stride) {
                line.push(point(at), (at, at), time_s);
            }
        } else {
            let middle = MapPoint {
                east_m: median(&east_m[start..end]),
                south_m: median(&south_m[start..end]),
            };
            line.push(middle, (start, end - 1), time_s);
        }
    }
    let last = count - 1;
    if moving[last] && line.vertices.last() != Some(&last) {
        line.push(point(last), (last, last), time_s);
    }
    // A stop at an end of the track is where it starts or ends, not a stop
    // on the way.
    for times_s in [&mut line.arrive_s, &mut line.leave_s] {
        if let ([start, .., end], Some(time_s)) = (times_s.as_mut_slice(), time_s) {
            (*start, *end) = (0.0, time_s[last]);
        }
    }
    line
}

// For each point, whether the track moves there. Short moves inside a
// stop belong to the stop, and short stops are not stops.
fn moving(east_m: &[f64], south_m: &[f64], time_s: &[f64], pace_s: f64) -> Vec<bool> {
    let count = time_s.len();
    let reach = ((SPEED_SPAN_S / pace_s).round_ties_even() as usize).max(1);
    let mut moving: Vec<bool> = (0..count)
        .map(|at| {
            let (from, to) = (at.saturating_sub(reach), (at + reach).min(count - 1));
            let gap_m = (east_m[to] - east_m[from]).hypot(south_m[to] - south_m[from]);
            gap_m / (time_s[to] - time_s[from]).max(1e-6) > MOVING_M_PER_S
        })
        .collect();
    for (start, end, is_moving) in runs(&moving) {
        if is_moving
            && time_s[end - 1] - time_s[start] < SHORTEST_MOVE_S
            && start > 0
            && end < count
        {
            moving[start..end].fill(false);
        }
    }
    for (start, end, is_moving) in runs(&moving) {
        if !is_moving && time_s[end - 1] - time_s[start] < SHORTEST_STOP_S {
            moving[start..end].fill(true);
        }
    }
    moving
}
