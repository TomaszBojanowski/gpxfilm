// SPDX-License-Identifier: GPL-3.0-or-later

use super::points::Point;
use super::step_lengths_m;
use super::time::year;
use crate::numbers::{above_all_before, median};
use crate::{Job, MadeUpTimes, Notice};

pub(crate) const SECONDS_PER_DAY: f64 = 86_400.0;
// Neighbouring points farther apart in time than this are not one recording.
const BROKEN_GAP_S: f64 = 7.0 * SECONDS_PER_DAY;
// Faster than this between points (400 km/h): times made up by a planner,
// or a position that jumped.
pub(crate) const IMPOSSIBLE_M_PER_S: f64 = 400.0 / 3.6;
const FIRST_REAL_YEAR: i64 = 2000;
// With fewer of its points timed than this share, a track is drawn
// without times.
const TIMED_SHARE: f64 = 0.9;
// With more of its points going back in time than this share, a gap
// backwards counts as a gap too.
const BACKWARDS_SHARE: f64 = 0.1;

// The times without the broken ones (epoch 0, the rollover of the GPS
// week). A run of times more than BROKEN_GAP_S away from the bulk of the
// times is broken when the times come back to the bulk after it, and at
// the start or the end when it has at most `few` points.
pub(crate) fn without_stray_times(times: &[Option<f64>], few: usize) -> Vec<Option<f64>> {
    let timed: Vec<(usize, f64)> = times
        .iter()
        .enumerate()
        .filter_map(|(at, time)| Some((at, (*time)?)))
        .collect();
    let mut runs: Vec<Vec<(usize, f64)>> = Vec::new();
    for (k, &point) in timed.iter().enumerate() {
        match runs.last_mut() {
            Some(run) if (point.1 - timed[k - 1].1).abs() <= BROKEN_GAP_S => run.push(point),
            _ => runs.push(vec![point]),
        }
    }
    if runs.len() < 2 {
        return times.to_vec();
    }
    let span = |run: &[(usize, f64)]| {
        run.iter().fold(
            (f64::INFINITY, f64::NEG_INFINITY),
            |(first, last), point| (first.min(point.1), last.max(point.1)),
        )
    };
    // Runs whose times lie within BROKEN_GAP_S of each other are one group.
    let mut by_start: Vec<usize> = (0..runs.len()).collect();
    by_start.sort_by(|&a, &b| span(&runs[a]).0.total_cmp(&span(&runs[b]).0));
    let mut group = vec![0; runs.len()];
    let mut group_ends: Vec<f64> = Vec::new();
    for k in by_start {
        let (first, last) = span(&runs[k]);
        match group_ends.last_mut() {
            Some(end) if first <= *end + BROKEN_GAP_S => *end = end.max(last),
            _ => group_ends.push(last),
        }
        group[k] = group_ends.len() - 1;
    }
    let size = |of: usize| {
        runs.iter()
            .zip(&group)
            .filter(|(_, in_group)| **in_group == of)
            .map(|(run, _)| run.len())
            .sum::<usize>()
    };
    // The first of the largest groups, as the bulk.
    let bulk = (0..group_ends.len())
        .rev()
        .max_by_key(|&of| size(of))
        .expect("there are at least two runs");
    let first = group
        .iter()
        .position(|&of| of == bulk)
        .expect("the bulk has a run");
    let last = group
        .iter()
        .rposition(|&of| of == bulk)
        .expect("the bulk has a run");
    let mut kept = times.to_vec();
    for (k, run) in runs.iter().enumerate() {
        if group[k] != bulk && ((first < k && k < last) || run.len() <= few) {
            for &(at, _) in run {
                kept[at] = None;
            }
        }
    }
    kept
}

// Zepp Life writes each fix twice, first without elevation: points at the
// same place and time become one.
pub(crate) fn merge_repeats(points: Vec<Point>) -> Vec<Point> {
    let mut merged: Vec<Point> = Vec::with_capacity(points.len());
    for point in points {
        let same = |before: &Point| {
            point.time_s.is_some()
                && point.time_s == before.time_s
                && (point.latitude_deg, point.longitude_deg)
                    == (before.latitude_deg, before.longitude_deg)
        };
        match merged.last_mut().filter(|before| same(before)) {
            Some(before) => {
                before.elevation_m = before.elevation_m.or(point.elevation_m);
                before.heart_rate_bpm = before.heart_rate_bpm.or(point.heart_rate_bpm);
            }
            None => merged.push(point),
        }
    }
    merged
}

// The points with their times when at least TIMED_SHARE of them have a
// usable one (the rest are left out) and the times do not look made up;
// otherwise every point, without times.
pub(crate) fn with_clean_times(points: Vec<Point>, keep_times: bool, job: &Job) -> Vec<Point> {
    let timed_count = points.iter().filter(|point| point.time_s.is_some()).count();
    let untimed = |points: Vec<Point>| {
        points
            .into_iter()
            .map(|point| Point {
                time_s: None,
                ..point
            })
            .collect()
    };
    if timed_count == 0 {
        return points;
    }
    if (timed_count as f64) < TIMED_SHARE * points.len() as f64 {
        job.notice(Notice::FewTimes {
            percent: 100 * timed_count / points.len(),
        });
        return untimed(points);
    }
    let timed: Vec<Point> = points
        .iter()
        .copied()
        .filter(|point| point.time_s.is_some())
        .collect();
    if !keep_times
        && timed.len() >= 2
        && let Some(why) = made_up(&timed)
    {
        job.notice(Notice::MadeUpTimes(why));
        return untimed(points);
    }
    if timed_count < points.len() {
        job.notice(Notice::SkippedPointsWithoutTime {
            count: points.len() - timed_count,
        });
    }
    timed
}

// Why the times look made up (a planned route with a pace, an old course
// export), or None. Every point has a time.
fn made_up(timed: &[Point]) -> Option<MadeUpTimes> {
    let times: Vec<f64> = timed.iter().filter_map(|point| point.time_s).collect();
    if year(times[0]) < FIRST_REAL_YEAR {
        return Some(MadeUpTimes::StartsIn {
            year: year(times[0]),
        });
    }
    let gaps: Vec<f64> = times.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let backwards = above_all_before(&times)
        .iter()
        .filter(|above| !**above)
        .count();
    let mostly_backwards = backwards as f64 > BACKWARDS_SHARE * times.len() as f64;
    let longest = gaps
        .iter()
        .map(|gap| if mostly_backwards { gap.abs() } else { *gap })
        .fold(f64::NEG_INFINITY, f64::max);
    if longest > BROKEN_GAP_S {
        return Some(MadeUpTimes::Gap {
            days: longest / SECONDS_PER_DAY,
        });
    }
    let speeds: Vec<f64> = step_lengths_m(timed)
        .iter()
        .zip(&gaps)
        .filter(|(_, gap)| **gap > 0.0)
        .map(|(step, gap)| step / gap)
        .collect();
    let typical = median(&speeds);
    (speeds.len() >= 2 && typical > IMPOSSIBLE_M_PER_S).then_some(MadeUpTimes::Speed {
        km_per_h: typical * 3.6,
    })
}
