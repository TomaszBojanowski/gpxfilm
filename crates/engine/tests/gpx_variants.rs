// SPDX-License-Identifier: GPL-3.0-or-later

//! Every file of tests/fixtures/gpx read as the reference program reads
//! it: the Python gpxfilm 0.2.1, whose results are in gpx_variants.tsv.

#![expect(clippy::unwrap_used, reason = "a panic is how a test fails")]

use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpxfilm_engine::{Error, Event, Job, Notice, Track, TrackOptions, read_track};

fn variants() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gpx")
}

// The track of a file and the notices of reading it.
fn read(gpx: &Path, options: &TrackOptions) -> (Result<Track, Error>, Vec<Notice>) {
    let notices = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&notices);
    let job = Job::new(move |event| {
        if let Event::Notice(notice) = event {
            heard.lock().unwrap().push(notice);
        }
    });
    let track = read_track(gpx, options, None, &job);
    let notices = notices.lock().unwrap().clone();
    (track, notices)
}

// What reading a file gave, as its line of gpx_variants.tsv: the name of
// the track, its distance and ascent in metres, its time and its stops in
// seconds, whether it has a heart rate, and the notices; or the error.
fn outcome(file: &str) -> String {
    let (track, notices) = read(&variants().join(file), &TrackOptions::default());
    let or_dash = |text: Option<String>| text.unwrap_or_else(|| "-".to_owned());
    let mut line = format!("{file}\t");
    match track {
        // The words of the XML reader about damaged XML are its own.
        Err(Error::DamagedXml { .. }) => line.push_str("refused\tDamagedXml"),
        Err(error) => write!(line, "refused\t{error:.1?}").unwrap(),
        Ok(track) => {
            let stops: Vec<String> = track
                .stops_s()
                .iter()
                .map(|stop_s| format!("{stop_s:.0}"))
                .collect();
            let notices: Vec<String> = notices
                .iter()
                .map(|notice| format!("{notice:.1?}"))
                .collect();
            write!(
                line,
                "{}\t{:.1}\t{}\t{}\t{}\t{}\t{}",
                or_dash(track.name().map(str::to_owned)),
                track.distance_m(),
                or_dash(track.ascent_m().map(|ascent_m| format!("{ascent_m:.1}"))),
                or_dash(track.time_s().map(|time_s| format!("{time_s:.0}"))),
                or_dash(Some(stops.join(",")).filter(|stops| !stops.is_empty())),
                if track.has_heart_rate() {
                    "heart rate"
                } else {
                    "-"
                },
                or_dash(Some(notices.join(" | ")).filter(|notices| !notices.is_empty())),
            )
            .unwrap();
        }
    }
    line
}

#[test]
fn every_variant_reads_as_the_reference_program_reads_it() {
    let table =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/gpx_variants.tsv"))
            .unwrap();
    let expected: Vec<&str> = table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let different: Vec<String> = expected
        .iter()
        .map(|line| outcome(line.split('\t').next().unwrap()))
        .zip(&expected)
        .filter(|(actual, expected)| actual != *expected)
        .map(|(actual, expected)| format!("expected {expected}\n  actual {actual}"))
        .collect();
    assert!(different.is_empty(), "{}", different.join("\n"));

    // No file of the folder is left out of the table; its two documents are.
    let mut in_folder: Vec<String> = fs::read_dir(variants())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| !matches!(name.as_str(), "README.md" | "make_variants.py"))
        .collect();
    in_folder.sort();
    let in_table: Vec<&str> = expected
        .iter()
        .map(|line| line.split('\t').next().unwrap())
        .collect();
    assert_eq!(in_table, in_folder);
}

// The distance and the ascent in metres and the time in seconds of a
// file read with the given options, rounded as the reference numbers are.
fn numbers(file: &str, options: &TrackOptions) -> (f64, Option<f64>, Option<f64>) {
    let track = read(&variants().join(file), options).0.unwrap();
    let hundredths = |number: f64| (number * 100.0).round() / 100.0;
    (
        hundredths(track.distance_m()),
        track.ascent_m().map(hundredths),
        track.time_s(),
    )
}

#[test]
fn a_track_chosen_by_its_number_is_drawn_alone() {
    // multi_apart.gpx has three tracks that do not touch; left alone, the
    // longest is drawn.
    let chosen = |track: usize| TrackOptions {
        track: Some(track),
        ..TrackOptions::default()
    };
    assert_eq!(
        numbers("multi_apart.gpx", &chosen(1)),
        (583.38, Some(31.0), Some(110.0))
    );
    assert_eq!(
        numbers("multi_apart.gpx", &chosen(2)),
        (1537.03, Some(85.0), Some(290.0))
    );
    assert_eq!(
        numbers("multi_apart.gpx", &chosen(3)),
        (476.99, Some(25.0), Some(90.0))
    );
    // Two routes that touch are joined unless one is asked for.
    assert_eq!(
        numbers("routes_touching.gpx", &chosen(2)),
        (583.36, Some(26.33), None)
    );
    let (_, notices) = read(&variants().join("routes_touching.gpx"), &chosen(2));
    assert_eq!(
        format!("{:?}", notices[1]),
        "ChosenTrack { kind: Route, number: 2 }"
    );
}

#[test]
fn a_number_the_file_does_not_have_is_refused() {
    for number in [0, 3] {
        let options = TrackOptions {
            track: Some(number),
            ..TrackOptions::default()
        };
        let (refused, _) = read(&variants().join("multi_touching.gpx"), &options);
        let refused = format!("{:?}", refused.unwrap_err());
        assert_eq!(
            refused,
            format!("NoSuchTrack {{ number: {number}, count: 2, kind: Track }}")
        );
    }
    // A file with one track has its number 1 and no other.
    let second = TrackOptions {
        track: Some(2),
        ..TrackOptions::default()
    };
    assert!(matches!(
        read(&variants().join("plain.gpx"), &second).0,
        Err(Error::NoSuchTrack { count: 1, .. })
    ));
}

#[test]
fn times_that_look_made_up_are_kept_on_request() {
    let keep = TrackOptions {
        keep_times: true,
        ..TrackOptions::default()
    };
    // fake_1970.gpx starts in 1970, late_start.gpx has a gap of years.
    assert_eq!(numbers("fake_1970.gpx", &TrackOptions::default()).2, None);
    assert_eq!(
        numbers("fake_1970.gpx", &keep),
        (583.38, Some(31.0), Some(110.0))
    );
    assert_eq!(
        numbers("late_start.gpx", &keep),
        (57.45, Some(1.67), Some(5.0))
    );
    let (_, notices) = read(&variants().join("fake_1970.gpx"), &keep);
    assert_eq!(notices, []);
}

#[test]
fn the_numbers_of_the_watch_replace_the_measured_ones() {
    let watch = TrackOptions {
        distance_km: Some(12.3),
        ascent_m: Some(456.0),
        ..TrackOptions::default()
    };
    assert_eq!(
        numbers("plain.gpx", &watch),
        (12300.0, Some(456.0), Some(110.0))
    );
    // An ascent for a file without elevation, too.
    let ascent = TrackOptions {
        ascent_m: Some(0.0),
        ..TrackOptions::default()
    };
    assert_eq!(numbers("route_rte_bare.gpx", &ascent).1, Some(0.0));
}

#[test]
fn numbers_no_watch_counts_are_refused() {
    let plain = variants().join("plain.gpx");
    for distance_km in [0.0, -1.0, 100_000.5, f64::NAN] {
        let options = TrackOptions {
            distance_km: Some(distance_km),
            ..TrackOptions::default()
        };
        assert!(
            matches!(read(&plain, &options).0, Err(Error::DistanceOption)),
            "{distance_km} km"
        );
    }
    for ascent_m in [-0.5, 1_000_000.5, f64::NAN] {
        let options = TrackOptions {
            ascent_m: Some(ascent_m),
            ..TrackOptions::default()
        };
        assert!(
            matches!(read(&plain, &options).0, Err(Error::AscentOption)),
            "{ascent_m} m"
        );
    }
}
