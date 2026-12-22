// SPDX-License-Identifier: GPL-3.0-or-later

// Reading a GPX file: from the bytes of any file an exporter may have
// written to the cleaned points of the one track to draw.

mod elevation;
mod file;
pub(crate) mod points;
mod spikes;
mod time;
pub(crate) mod times;
mod tracks;
mod xml;

use std::path::Path;

use points::{MAX_LATITUDE_DEG, Point, Waypoint};

use crate::projection::EARTH_RADIUS_M;
use crate::{Error, Job, Notice, UnusableElevation};

// A track whose points all lie within this is one place, not a route.
const ONE_PLACE_M: f64 = 20.0;
const M_PER_DEGREE: f64 = 111_320.0;
// Stray times at the ends of a track are broken when they are at most
// this many points, or this share of the timed points if that is more.
const FEW_STRAY_POINTS: usize = 3;
const FEW_STRAY_SHARE: usize = 100;

// The track to draw as the file has it, cleaned of what cannot be right.
pub(crate) struct Reading {
    pub(crate) points: Vec<Point>,
    pub(crate) name: Option<String>,
    pub(crate) waypoints: Vec<Waypoint>,
    // Why the elevation of the file was dropped, to be told once the track
    // is known to move.
    pub(crate) unusable_elevation: Option<UnusableElevation>,
}

pub(crate) fn read(
    path: &Path,
    keep_times: bool,
    track: Option<usize>,
    job: &Job,
) -> Result<Reading, Error> {
    let mut contents = points::contents(&file::gpx_root(path)?);
    if contents.recorded.is_empty() {
        return Err(
            if contents.beyond_map_in_tracks > 0
                && contents.beyond_map_in_tracks >= contents.unusable_in_tracks
            {
                Error::TrackBeyondMap {
                    latitude_deg: MAX_LATITUDE_DEG,
                }
            } else if contents.unusable_in_tracks > 0 {
                Error::NoValidPosition
            } else if contents.has_track_element {
                Error::TrackWithoutPoints
            } else if !contents.waypoints.is_empty() {
                Error::OnlyWaypoints
            } else {
                Error::NoTrack
            },
        );
    }
    if contents.unusable > 0 {
        job.notice(Notice::SkippedPointsWithoutPosition {
            count: contents.unusable,
        });
    }
    if contents.beyond_map > 0 {
        job.notice(Notice::SkippedPointsBeyondMap {
            count: contents.beyond_map,
        });
    }
    // Broken times inside each track first, then between the joined tracks.
    let timed = contents
        .recorded
        .iter()
        .flat_map(|track| &track.points)
        .filter(|point| point.time_s.is_some())
        .count();
    for recorded in &mut contents.recorded {
        set_times(
            &mut recorded.points,
            FEW_STRAY_POINTS.max(timed / FEW_STRAY_SHARE),
        );
    }
    let (mut points, name) = tracks::chosen(contents.recorded, contents.kind, track, job)?;
    set_times(&mut points, 0);
    let mut points = times::with_clean_times(times::merge_repeats(points), keep_times, job);
    let spikes = spikes::spikes(&points);
    if !spikes.is_empty() {
        job.notice(Notice::SkippedSpikes {
            count: spikes.len(),
        });
        let mut at = 0;
        points.retain(|_| {
            at += 1;
            !spikes.contains(&(at - 1))
        });
    }
    if points.len() < 2 {
        return Err(Error::OnePoint);
    }
    let span = |of: fn(&Point) -> f64| {
        let (low, high) = points
            .iter()
            .map(of)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
                (low.min(v), high.max(v))
            });
        high - low
    };
    let east_west = span(|point| point.longitude_deg) * points[0].latitude_deg.to_radians().cos();
    if span(|point| point.latitude_deg).hypot(east_west) * M_PER_DEGREE < ONE_PLACE_M {
        return Err(Error::OnePlace);
    }
    let (points, unusable_elevation) = elevation::with_clean_elevation(points);
    Ok(Reading {
        points,
        name: name.or(contents.metadata_name),
        waypoints: contents.waypoints,
        unusable_elevation,
    })
}

fn set_times(points: &mut [Point], few: usize) {
    let times: Vec<_> = points.iter().map(|point| point.time_s).collect();
    for (point, time_s) in points
        .iter_mut()
        .zip(times::without_stray_times(&times, few))
    {
        point.time_s = time_s;
    }
}

// The distance in metres from each point to the next, on a flat map
// around the two: good enough for neighbours.
pub(crate) fn step_lengths_m(points: &[Point]) -> Vec<f64> {
    points
        .windows(2)
        .map(|pair| {
            let (from, to) = (pair[0], pair[1]);
            let north = (to.latitude_deg - from.latitude_deg).to_radians();
            let middle = f64::midpoint(from.latitude_deg, to.latitude_deg).to_radians();
            let east = (to.longitude_deg - from.longitude_deg).to_radians() * middle.cos();
            EARTH_RADIUS_M * north.hypot(east)
        })
        .collect()
}
