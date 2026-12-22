// SPDX-License-Identifier: GPL-3.0-or-later

use crate::Track;
use crate::numbers::{interpolate, median, running_sum};
use crate::track::Times;
use crate::track::climb::Climb;

// How many places along the route have their numbers.
const PLACES: usize = 421;
// The speed is measured between the places this many before and after,
const SPEED_REACH: usize = 8;
// and each is the middle one of this many on both sides.
const SPEED_CALM: usize = 4;
// Faster than this many times the typical speed is a jump of the GPS.
const SPRINT: f64 = 3.0;

// The numbers of a track along its line.
pub(super) struct Series {
    // At each vertex of the line: how far along it is, and the distance
    // the film shows there.
    along_m: Vec<f64>,
    shown_m: Vec<f64>,
    pub(super) times: Option<Times>,
    pub(super) total_ascent_m: f64,
    pub(super) highest_m: f64,
    // At evenly spaced places.
    pub(super) at_m: Vec<f64>,
    pub(super) elevation_m: Vec<f64>,
    ascent_m: Vec<f64>,
    // NaN where there was no reading.
    pub(super) heart_rate_bpm: Option<Vec<f64>>,
    pub(super) speed_km_per_h: Option<Vec<f64>>,
}

impl Series {
    pub(super) fn new(track: &Track, climb: &Climb) -> Self {
        let length_m = track.length_m();
        let at_m: Vec<f64> = (0..PLACES)
            .map(|place| length_m * place as f64 / (PLACES - 1) as f64)
            .collect();
        let along = |values: &[f64]| at_places(&at_m, &track.along_m, values);
        Self {
            along_m: track.along_m.clone(),
            shown_m: track.shown_m.clone(),
            times: track.times.clone(),
            total_ascent_m: climb.total_m(),
            highest_m: climb
                .elevation_m
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max),
            elevation_m: along(&climb.elevation_m),
            ascent_m: along(&climb.ascent_m),
            heart_rate_bpm: track.heart_rate_bpm.as_deref().map(along),
            speed_km_per_h: speed_km_per_h(track, &at_m),
            at_m,
        }
    }

    pub(super) fn length_m(&self) -> f64 {
        self.at_m[self.at_m.len() - 1]
    }

    pub(super) fn elevation_at(&self, at_m: f64) -> f64 {
        interpolate(at_m, &self.at_m, &self.elevation_m)
    }

    pub(super) fn ascent_at(&self, at_m: f64) -> f64 {
        interpolate(at_m, &self.at_m, &self.ascent_m)
    }

    // The whole distance the film shows.
    pub(super) fn length_shown_m(&self) -> f64 {
        self.shown_m[self.shown_m.len() - 1]
    }

    // The distance the film shows at a place along the line.
    pub(super) fn shown_at(&self, at_m: f64) -> f64 {
        interpolate(at_m, &self.along_m, &self.shown_m)
    }

    // When the track left a place along the line, in seconds from its
    // start; 0 for a track without times.
    pub(super) fn time_at(&self, at_m: f64) -> f64 {
        self.times
            .as_ref()
            .map_or(0.0, |times| times.time_s(at_m, &self.along_m))
    }
}

fn at_places(at_m: &[f64], along_m: &[f64], values: &[f64]) -> Vec<f64> {
    at_m.iter()
        .map(|&at_m| interpolate(at_m, along_m, values))
        .collect()
}

// The speed on the way, the stops left out. It is that of the distance
// shown on the film, so it agrees with its counter.
fn speed_km_per_h(track: &Track, at_m: &[f64]) -> Option<Vec<f64>> {
    let times = track.times.as_ref()?;
    let stops_s = times
        .leave_s
        .iter()
        .zip(&times.arrive_s)
        .map(|(leave, arrive)| leave - arrive);
    let moving_s: Vec<f64> = times
        .arrive_s
        .iter()
        .zip(running_sum(stops_s))
        .map(|(arrive, stood)| arrive - stood)
        .collect();
    let time_s = at_places(at_m, &track.along_m, &moving_s);
    let shown_m = at_places(at_m, &track.along_m, &track.shown_m);
    let last = at_m.len() - 1;
    let raw: Vec<f64> = (0..=last)
        .map(|at| {
            let (from, to) = (at.saturating_sub(SPEED_REACH), (at + SPEED_REACH).min(last));
            (shown_m[to] - shown_m[from]) / (time_s[to] - time_s[from]).max(1.0) * 3.6
        })
        .collect();
    let calm: Vec<f64> = (0..=last as isize)
        .map(|at| {
            let reach = SPEED_CALM as isize;
            // Beyond the ends the first and the last value repeat.
            let around: Vec<f64> = (at - reach..=at + reach)
                .map(|near| raw[near.clamp(0, last as isize) as usize])
                .collect();
            median(&around)
        })
        .collect();
    let fastest = SPRINT * median(&calm);
    Some(calm.into_iter().map(|speed| speed.min(fastest)).collect())
}
