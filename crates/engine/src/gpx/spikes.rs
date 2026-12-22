// SPDX-License-Identifier: GPL-3.0-or-later

use super::points::Point;
use super::times::IMPOSSIBLE_M_PER_S;
use crate::numbers::{above_all_before, median};
use crate::projection::MEAN_EARTH_RADIUS_M;

// A jump off the track is longer than this,
const FAR_M: f64 = 30.0;
// and longer than this many typical steps around it,
const FAR_STEPS: f64 = 8.0;
// while the points before and after it lie closer together than this
// share of the jump.
const BACK_SHARE: f64 = 0.5;
// A spike is at most this many points in a row.
const LONGEST_RUN: usize = 5;
// The steps before and after a spike that say what a typical step is.
const NEARBY_STEPS: usize = 5;
// The ends of a track shorter than this are not judged.
const MIN_POINTS_FOR_ENDS: usize = LONGEST_RUN + 8;

// A track with times, flattened around its middle, for looking at jumps.
struct Flat {
    x_m: Vec<f64>,
    y_m: Vec<f64>,
    // From each point to the next.
    step_m: Vec<f64>,
    time_s: Vec<f64>,
}

impl Flat {
    fn gap_m(&self, from: usize, to: usize) -> f64 {
        (self.x_m[to] - self.x_m[from]).hypot(self.y_m[to] - self.y_m[from])
    }

    // From one point to another faster than anything travels, with time
    // going forward.
    fn fast(&self, from: usize, to: usize) -> bool {
        let seconds = self.time_s[to] - self.time_s[from];
        seconds > 0.0 && self.gap_m(from, to) / seconds > IMPOSSIBLE_M_PER_S
    }

    // What counts as far near the given steps (either stretch may be
    // empty): FAR_STEPS typical steps there, of the whole track where there
    // are none, and at least FAR_M.
    fn far_m(&self, before: std::ops::Range<usize>, after: std::ops::Range<usize>) -> f64 {
        let last = self.step_m.len();
        let within = |steps: std::ops::Range<usize>| {
            &self.step_m[steps.start.min(last)..steps.end.min(last)]
        };
        let near = [within(before), within(after)].concat();
        let typical = if near.is_empty() {
            median(&self.step_m)
        } else {
            median(&near)
        };
        FAR_M.max(FAR_STEPS * typical)
    }
}

// The places of the position spikes in a track with times: a run of up to
// LONGEST_RUN points that jumps off the track and comes back close to
// where it left, either far or faster than anything travels both ways;
// and the first or the last point when it lies far from the nearest point
// kept, or the way there is impossibly fast. A track without times keeps
// every point: in a planned route a long straight way out and back (a
// jetty, a line drawn to a summit) looks just like a spike.
pub(crate) fn spikes(points: &[Point]) -> Vec<usize> {
    let Some(times): Option<Vec<f64>> = points.iter().map(|point| point.time_s).collect() else {
        return Vec::new();
    };
    // One time for every point, or time running backwards: such a track
    // is drawn without times.
    if !above_all_before(&times).contains(&true) {
        return Vec::new();
    }
    let count = points.len();
    let mean_latitude = points
        .iter()
        .map(|point| point.latitude_deg.to_radians())
        .sum::<f64>()
        / count as f64;
    let x_m: Vec<f64> = points
        .iter()
        .map(|point| MEAN_EARTH_RADIUS_M * point.longitude_deg.to_radians() * mean_latitude.cos())
        .collect();
    let y_m: Vec<f64> = points
        .iter()
        .map(|point| MEAN_EARTH_RADIUS_M * point.latitude_deg.to_radians())
        .collect();
    let step_m = (1..count)
        .map(|to| (x_m[to] - x_m[to - 1]).hypot(y_m[to] - y_m[to - 1]))
        .collect();
    let flat = Flat {
        x_m,
        y_m,
        step_m,
        time_s: times,
    };

    let mut found = Vec::new();
    let mut at = 1;
    while at + 1 < count {
        // No jump into this point: nothing to look at.
        let end = if flat.step_m[at - 1] > FAR_M || flat.fast(at - 1, at) {
            run_end(&flat, at)
        } else {
            None
        };
        match end {
            Some(after) => {
                found.extend(at..after);
                // That point came back to the track: the next look starts after it.
                at = after + 1;
            }
            None => at += 1,
        }
    }
    if count >= MIN_POINTS_FOR_ENDS {
        // The first fix may come from where the watch was switched off.
        let kept: Vec<usize> = (0..count).filter(|at| !found.contains(at)).collect();
        let (second, second_last) = (kept[1], kept[kept.len() - 2]);
        let last = count - 1;
        if flat.gap_m(0, second) > flat.far_m(0..0, second..second + NEARBY_STEPS)
            || (flat.fast(0, second) && !flat.fast(second, (second + 1).min(last)))
        {
            found.push(0);
        }
        if flat.gap_m(second_last, last)
            > flat.far_m(second_last.saturating_sub(NEARBY_STEPS)..second_last, 0..0)
            || (flat.fast(second_last, last)
                && !flat.fast(second_last.saturating_sub(1), second_last))
        {
            found.push(last);
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

// The first point after the spike that starts at `start`, or None when the
// jump into `start` is not a spike.
fn run_end(flat: &Flat, start: usize) -> Option<usize> {
    let last = flat.time_s.len() - 1;
    (start + 1..=(start + LONGEST_RUN).min(last)).find(|&after| {
        let (jump_in, jump_out) = (flat.step_m[start - 1], flat.step_m[after - 1]);
        let far = flat.far_m(
            start.saturating_sub(NEARBY_STEPS + 1)..start - 1,
            after..after + NEARBY_STEPS,
        );
        let back = flat.gap_m(start - 1, after) < BACK_SHARE * jump_in.min(jump_out);
        let far_both_ways = jump_in > far && jump_out > far;
        let fast_both_ways = flat.fast(start - 1, start) && flat.fast(after - 1, after);
        back && (far_both_ways || fast_both_ways)
    })
}
