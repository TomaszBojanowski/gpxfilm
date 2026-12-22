// SPDX-License-Identifier: GPL-3.0-or-later

use super::points::{Point, Recorded};
use super::step_lengths_m;
use crate::{Error, Job, Notice, TrackKind, TrackSummary};

// Tracks closer than this (the end of one, the start of the next) make
// one route.
const TOUCHING_M: f64 = 1000.0;

// The points and the name of what is drawn from a file. Tracks that touch
// are joined; when not all of them touch, the longest stretch of touching
// tracks is drawn. `choice` draws exactly the track of that number,
// counted from 1.
pub(crate) fn chosen(
    mut recorded: Vec<Recorded>,
    kind: TrackKind,
    choice: Option<usize>,
    job: &Job,
) -> Result<(Vec<Point>, Option<String>), Error> {
    if recorded.len() == 1 && matches!(choice, None | Some(1)) {
        let only = recorded.remove(0);
        return Ok((only.points, only.name));
    }
    let first_time = |track: &Recorded| track.points.iter().find_map(|point| point.time_s);
    // In the order of time when every track has times.
    if recorded.iter().all(|track| first_time(track).is_some()) {
        recorded.sort_by(|a, b| {
            first_time(a)
                .partial_cmp(&first_time(b))
                .expect("times are numbers")
        });
    }
    let length_m = |track: &Recorded| step_lengths_m(&track.points).iter().sum::<f64>();
    let tracks = recorded.iter().map(|track| TrackSummary {
        name: track.name.clone(),
        length_km: length_m(track) / 1000.0,
    });
    job.notice(Notice::SeveralTracks {
        kind,
        tracks: tracks.collect(),
    });

    let mut stretches = Vec::new();
    stretches.push(0..1);
    for next in 1..recorded.len() {
        let before = recorded[next - 1].points[recorded[next - 1].points.len() - 1];
        let gap_m = step_lengths_m(&[before, recorded[next].points[0]])[0];
        match stretches.last_mut() {
            Some(stretch) if gap_m <= TOUCHING_M => stretch.end = next + 1,
            _ => stretches.push(next..next + 1),
        }
    }
    let drawn = if let Some(number) = choice {
        if !(1..=recorded.len()).contains(&number) {
            return Err(Error::NoSuchTrack {
                number,
                count: recorded.len(),
                kind,
            });
        }
        job.notice(Notice::ChosenTrack { kind, number });
        number - 1..number
    } else if let [all] = stretches.as_slice() {
        job.notice(Notice::JoinedTracks { kind });
        all.clone()
    } else {
        let length_of = |stretch: &std::ops::Range<usize>| {
            recorded[stretch.clone()].iter().map(length_m).sum::<f64>()
        };
        // The first of the longest stretches.
        let longest = stretches
            .iter()
            .rev()
            .max_by(|a, b| length_of(a).total_cmp(&length_of(b)))
            .expect("there is at least one stretch")
            .clone();
        job.notice(Notice::LongestStretch {
            kind,
            first: longest.start + 1,
            last: longest.end,
            of: recorded.len(),
        });
        longest
    };
    let name = recorded[drawn.start].name.clone();
    let points = recorded
        .drain(drawn)
        .flat_map(|track| track.points)
        .collect();
    Ok((points, name))
}
