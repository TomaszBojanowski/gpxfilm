// SPDX-License-Identifier: GPL-3.0-or-later

// From the cleaned points of a file to the track of a film: the line to
// draw, with each stop as one point, and the numbers of the track.

pub(crate) mod climb;
mod distance;
mod heart_rate;
mod line;
mod title;

use std::path::Path;

use climb::Climb;
use line::at_vertices;

use crate::gpx::points::Point;
use crate::gpx::points::Waypoint;
use crate::numbers::{above_all_before, interpolate, running_sum};
use crate::projection::{MapPoint, Projection};
use crate::{Error, Job, Network, Notice, gpx, map};

// A line shorter than this is one stop, not a route.
const MIN_ROUTE_M: f64 = 1.0;
// With an elevation at more of its points than this share, a track takes
// its elevation from the file; the gaps are filled.
const ELEVATION_SHARE: f64 = 0.9;
// The elevation of a file is noise when its ascent is more than this many
// times that of the terrain model, and more than this much above it.
const NOISY_SHARE: f64 = 1.2;
const NOISY_ASCENT_M: f64 = 50.0;
// A track is a loop when its ends are at most this far apart.
const LOOP_GAP_M: f64 = 150.0;
const LOOP_GAP_SHARE: f64 = 0.02;
// The largest numbers a watch may have counted.
const LONGEST_DISTANCE_KM: f64 = 100_000.0;
const HIGHEST_ASCENT_M: f64 = 1_000_000.0;

/// How a file is read as a track.
#[derive(Debug, Clone, Copy, Default)]
pub struct TrackOptions {
    /// Keep the times of the file even when they look made up.
    pub keep_times: bool,
    /// The number of the track or route to draw, counted from 1, when the
    /// file has several; otherwise the tracks that touch are joined.
    pub track: Option<usize>,
    /// The distance from the watch, in kilometres, to show in place of the
    /// one measured on the track.
    pub distance_km: Option<f64>,
    /// The total ascent from the watch, in metres, to show in place of the
    /// one measured on the track.
    pub ascent_m: Option<f64>,
    /// Leave out the heart rate, even if the file has it.
    pub no_heart_rate: bool,
}

/// The track of a film: the route to draw and its numbers.
#[derive(Debug)]
pub struct Track {
    name: Option<String>,
    // The name of the file, without its extension.
    file: String,
    // Places with a name of their own in the file.
    pub(crate) waypoints: Vec<Waypoint>,
    pub(crate) projection: Projection,
    // The line to draw; a stop is one point of it.
    pub(crate) line: Vec<MapPoint>,
    // At each point of the line: how long the line is up to there, and the
    // distance the film shows there.
    pub(crate) along_m: Vec<f64>,
    pub(crate) shown_m: Vec<f64>,
    pub(crate) times: Option<Times>,
    pub(crate) heart_rate_bpm: Option<Vec<f64>>,
    climb: Option<Climb>,
    watch_ascent_m: Option<f64>,
    // The recorded points and their times, for an elevation that comes
    // from the map of the frame.
    recorded: Vec<MapPoint>,
    recorded_s: Option<Vec<f64>>,
    vertices: Vec<usize>,
}

// When a track was where, in seconds from its start, which is itself in
// seconds since 1970-01-01 UTC.
#[derive(Debug, Clone)]
pub(crate) struct Times {
    pub(crate) start_s: f64,
    // At each point of the line; a stop has two times, other points one.
    pub(crate) arrive_s: Vec<f64>,
    pub(crate) leave_s: Vec<f64>,
}

impl Times {
    pub(crate) fn total_s(&self) -> f64 {
        self.arrive_s[self.arrive_s.len() - 1]
    }

    // How long the track stood still.
    pub(crate) fn stood_s(&self) -> f64 {
        let stops = self.leave_s.iter().zip(&self.arrive_s);
        stops.map(|(leave, arrive)| leave - arrive).sum()
    }

    // Where the track was at a time: how far along the line whose points
    // lie at `along_m`.
    pub(crate) fn place(&self, at_s: f64, along_m: &[f64]) -> f64 {
        let at_s = at_s.clamp(0.0, self.total_s());
        let from = step_before(at_s, &self.arrive_s);
        let moving_s = (self.arrive_s[from + 1] - self.leave_s[from]).max(1e-6);
        let share = ((at_s - self.leave_s[from]) / moving_s).clamp(0.0, 1.0);
        along_m[from] + (along_m[from + 1] - along_m[from]) * share
    }

    // When the track left a place `at_m` along the line: the clock jumps
    // over a stop.
    pub(crate) fn time_s(&self, at_m: f64, along_m: &[f64]) -> f64 {
        let from = step_before(at_m, along_m);
        let step_m = (along_m[from + 1] - along_m[from]).max(1e-9);
        let share = ((at_m - along_m[from]) / step_m).clamp(0.0, 1.0);
        self.leave_s[from] + (self.arrive_s[from + 1] - self.leave_s[from]) * share
    }
}

// The place in a rising list of the last value at or before `at`, which is
// never the last of the list.
fn step_before(at: f64, values: &[f64]) -> usize {
    let after = values.partition_point(|value| *value <= at);
    after.saturating_sub(1).min(values.len() - 2)
}

impl Track {
    /// The name of the track in the file, or of the file in its metadata.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// What the film is called when nothing else names it: the name of the
    /// track without the dates at its ends and the kind of activity, or of
    /// its file.
    #[must_use]
    pub fn title(&self) -> &str {
        title::title(self.name(), &self.file)
    }

    // The latitude and the longitude of the middle of the recording.
    /// When the track starts, in seconds since 1970-01-01 UTC; None for a
    /// track without times.
    #[must_use]
    pub fn start_unix_s(&self) -> Option<f64> {
        Some(self.times.as_ref()?.start_s)
    }

    /// How many recorded points the track has.
    #[must_use]
    pub fn point_count(&self) -> usize {
        self.recorded.len()
    }

    pub(crate) fn middle_deg(&self) -> (f64, f64) {
        let middle = |of: fn(&MapPoint) -> f64| {
            let (low, high) = self
                .recorded
                .iter()
                .map(of)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
                    (low.min(v), high.max(v))
                });
            f64::midpoint(low, high)
        };
        self.projection.position_deg(MapPoint {
            east_m: middle(|point| point.east_m),
            south_m: middle(|point| point.south_m),
        })
    }

    /// The distance in metres, as a watch would count it, or the one
    /// given in the options.
    #[must_use]
    pub fn distance_m(&self) -> f64 {
        self.shown_m[self.shown_m.len() - 1]
    }

    /// The total ascent in metres: the one given in the options, that of
    /// the elevation in the file, or that of the terrain model. None when
    /// there is none of them.
    #[must_use]
    pub fn ascent_m(&self) -> Option<f64> {
        self.watch_ascent_m
            .or(self.climb.as_ref().map(Climb::total_m))
    }

    /// The time from the first point to the last, in seconds. None for a
    /// track without times.
    #[must_use]
    pub fn time_s(&self) -> Option<f64> {
        self.times.as_ref().map(Times::total_s)
    }

    /// How long each stop on the way took, in seconds, in the order of
    /// the route.
    #[must_use]
    pub fn stops_s(&self) -> Vec<f64> {
        let Some(times) = &self.times else {
            return Vec::new();
        };
        let between = 1..times.arrive_s.len() - 1;
        between
            .map(|at| times.leave_s[at] - times.arrive_s[at])
            .filter(|stop_s| *stop_s > 0.0)
            .collect()
    }

    /// Whether the track has a heart rate over enough of the route to show it.
    #[must_use]
    pub fn has_heart_rate(&self) -> bool {
        self.heart_rate_bpm.is_some()
    }

    // Whether the track ends where it started.
    pub(crate) fn is_loop(&self) -> bool {
        let (start, end) = (self.line[0], self.line[self.line.len() - 1]);
        start.distance_m(end) < LOOP_GAP_M.max(LOOP_GAP_SHARE * self.length_m())
    }

    // The point of the line nearest to a place `at_m` along it.
    pub(crate) fn nearest_vertex(&self, at_m: f64) -> MapPoint {
        let off = |vertex: usize| (self.along_m[vertex] - at_m).abs();
        let nearest = (0..self.line.len())
            .min_by(|a, b| off(*a).total_cmp(&off(*b)))
            .expect("a track has a line");
        self.line[nearest]
    }

    pub(crate) fn length_m(&self) -> f64 {
        self.along_m[self.along_m.len() - 1]
    }

    // The elevation and the ascent at each point of the line, ending on
    // the ascent from the watch. A track without an elevation takes that
    // of the map of the frame, which `on_map` reads.
    pub(crate) fn climb(&self, on_map: impl Fn(MapPoint) -> f64) -> Climb {
        let mut climb = self.climb.clone().unwrap_or_else(|| {
            let ground_m: Vec<f64> = self.recorded.iter().map(|&point| on_map(point)).collect();
            Climb::new(&ground_m, self.recorded_s.as_deref(), climb::FRAME_NOISE_M)
                .at(&self.vertices)
        });
        if let Some(watch_m) = self.watch_ascent_m {
            let total_m = climb.total_m();
            for (ascent_m, shown_m) in climb.ascent_m.iter_mut().zip(&self.shown_m) {
                // Where nothing was climbed, it grows with the distance.
                *ascent_m = watch_m
                    * if total_m > 0.0 {
                        *ascent_m / total_m
                    } else {
                        shown_m / self.distance_m()
                    };
            }
        }
        climb
    }
}

/// Reads the track of a GPX file, cleaned of what cannot be right: points
/// without a place, broken or made-up times, position spikes, placeholder
/// elevations. What it left out or decided goes to `job` as notices. With
/// a `network`, the ascent is that of the terrain model when the file has
/// no elevation or a very noisy one.
///
/// # Errors
///
/// When the file cannot be read, is not a GPX file, or has no track that
/// can be drawn; the error says which.
pub fn read_track(
    path: &Path,
    options: &TrackOptions,
    network: Option<&Network>,
    job: &Job,
) -> Result<Track, Error> {
    if options
        .distance_km
        .is_some_and(|km| !(km > 0.0 && km <= LONGEST_DISTANCE_KM))
    {
        return Err(Error::DistanceOption);
    }
    if options
        .ascent_m
        .is_some_and(|m| !(0.0..=HIGHEST_ASCENT_M).contains(&m))
    {
        return Err(Error::AscentOption);
    }
    let reading = gpx::read(path, options.keep_times, options.track, job)?;
    let (points, time_s) = going_forward(reading.points, job);
    let time_s = time_s.as_deref();
    let latitude_deg: Vec<f64> = points.iter().map(|point| point.latitude_deg).collect();
    let longitude_deg: Vec<f64> = points.iter().map(|point| point.longitude_deg).collect();
    let projection = Projection::of_track(&latitude_deg);
    let recorded: Vec<MapPoint> = points
        .iter()
        .map(|point| projection.point(point.latitude_deg, point.longitude_deg))
        .collect();
    let line = line::cleaned(&recorded, time_s);
    let line_step_m = steps_m(&line.points);
    let along_m = running_sum(line_step_m.iter().copied());
    if line.points.len() < 2 || along_m[along_m.len() - 1] < MIN_ROUTE_M {
        return Err(Error::NoMovement);
    }
    if let Some(why) = reading.unusable_elevation {
        job.notice(Notice::UnusableElevation(why));
    }
    let heart_rate_bpm: Vec<Option<f64>> = points
        .iter()
        .map(|point| point.heart_rate_bpm.filter(|_| !options.no_heart_rate))
        .collect();
    let heart_rate_bpm = heart_rate::at_line(
        &heart_rate_bpm,
        &time_s.map_or_else(|| running_sum(steps_m(&recorded)), <[f64]>::to_vec),
        time_s.is_some(),
        &line.vertices,
        &line_step_m,
    )
    .unwrap_or_else(|heart_rate::Sparse| {
        job.notice(Notice::SparseHeartRate);
        None
    });
    let mut climb = file_climb(&points, time_s);
    if let Some(network) = network {
        climb = checked_climb(climb, &latitude_deg, &longitude_deg, time_s, network, job)?;
    }
    let watch_m = distance::watch_distances_m(&latitude_deg, &longitude_deg, time_s);
    let mut shown_m = at_vertices(&watch_m, &line.vertices);
    if let Some(km) = options.distance_km {
        // A track the watch counted nothing on grows with its line.
        let measured = if watch_m[watch_m.len() - 1] > 0.0 {
            &shown_m
        } else {
            &along_m
        };
        let total_m = measured[measured.len() - 1];
        shown_m = measured.iter().map(|m| m / total_m * km * 1000.0).collect();
    }
    Ok(Track {
        name: reading.name,
        file: path
            .file_stem()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
        waypoints: reading.waypoints,
        projection,
        line: line.points,
        along_m,
        shown_m,
        times: points[0]
            .time_s
            .filter(|_| time_s.is_some())
            .map(|start_s| Times {
                start_s,
                arrive_s: line.arrive_s,
                leave_s: line.leave_s,
            }),
        heart_rate_bpm,
        climb: climb.map(|climb| climb.at(&line.vertices)),
        watch_ascent_m: options.ascent_m,
        recorded,
        recorded_s: time_s.map(<[f64]>::to_vec),
        vertices: line.vertices,
    })
}

// The points whose time is later than that of all before them, and their
// times in seconds from the first; every point and no times when some have
// none or time stands still.
fn going_forward(points: Vec<Point>, job: &Job) -> (Vec<Point>, Option<Vec<f64>>) {
    let Some(time_s) = points
        .iter()
        .map(|point| Some(point.time_s? - points[0].time_s?))
        .collect::<Option<Vec<f64>>>()
    else {
        return (points, None);
    };
    let forward = std::iter::once(true).chain(above_all_before(&time_s));
    let (kept, kept_s): (Vec<Point>, Vec<f64>) = points
        .iter()
        .copied()
        .zip(time_s.iter().copied())
        .zip(forward)
        .filter_map(|(point, forward)| forward.then_some(point))
        .unzip();
    if kept.len() < 2 {
        job.notice(Notice::TimesStandStill);
        return (points, None);
    }
    (kept, Some(kept_s))
}

fn steps_m(points: &[MapPoint]) -> Vec<f64> {
    points
        .windows(2)
        .map(|pair| pair[0].distance_m(pair[1]))
        .collect()
}

// The elevation of the file, or that of the terrain model when the file
// has none or one that climbs so much more that it must be noise (a phone
// without a barometer).
fn checked_climb(
    file: Option<Climb>,
    latitude_deg: &[f64],
    longitude_deg: &[f64],
    time_s: Option<&[f64]>,
    network: &Network,
    job: &Job,
) -> Result<Option<Climb>, Error> {
    let ground_m = match map::terrain::elevation_along_m(latitude_deg, longitude_deg, network, job)?
    {
        Ok(Some(ground_m)) => ground_m,
        Ok(None) => return Ok(file),
        Err(refusal) => {
            job.notice(Notice::NoTerrainModel {
                reason: refusal.to_string(),
            });
            return Ok(file);
        }
    };
    let model = Climb::new(&ground_m, time_s, climb::MODEL_NOISE_M);
    if let Some(file) = file {
        let (file_m, model_m) = (file.total_m(), model.total_m());
        if file_m <= NOISY_SHARE * model_m || file_m - model_m <= NOISY_ASCENT_M {
            return Ok(Some(file));
        }
        job.notice(Notice::NoisyElevation { file_m, model_m });
    }
    Ok(Some(model))
}

// The elevation of the file, its gaps filled; None when too few points
// have one.
fn file_climb(points: &[Point], time_s: Option<&[f64]>) -> Option<Climb> {
    let known: Vec<(f64, f64)> = points
        .iter()
        .enumerate()
        .filter_map(|(at, point)| Some((at as f64, point.elevation_m?)))
        .collect();
    if known.len() as f64 / points.len() as f64 <= ELEVATION_SHARE {
        return None;
    }
    let (at, elevation_m): (Vec<f64>, Vec<f64>) = known.into_iter().unzip();
    let filled: Vec<f64> = (0..points.len())
        .map(|point| interpolate(point as f64, &at, &elevation_m))
        .collect();
    Some(Climb::new(&filled, time_s, climb::FILE_NOISE_M))
}
