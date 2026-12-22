// SPDX-License-Identifier: GPL-3.0-or-later

//! The rules of cleaning a track, each on a walk made for it: a steady
//! walk to the north-east with one thing wrong. The numbers expected are
//! those of the reference program, the Python gpxfilm 0.2.1, on the same
//! files.

#![expect(clippy::unwrap_used, reason = "a panic is how a test fails")]

use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpxfilm_engine::{Event, Job, Notice, Track, TrackOptions, read_track};

// A point of a walk: metres north and east of its start, seconds from
// its start, and what else the file says of it.
#[derive(Clone, Copy)]
struct Fix {
    north_m: f64,
    east_m: f64,
    at_s: f64,
    elevation_m: Option<f64>,
    heart_rate_bpm: Option<f64>,
}

const START_LATITUDE_DEG: f64 = 49.5;
const START_LONGITUDE_DEG: f64 = 20.0;
const M_PER_DEGREE: f64 = 111_320.0;

// A walk of `count` fixes, one every `every_s` seconds, at 1 m/s to the
// north-east, climbing a metre every ten.
fn walk(count: usize, every_s: f64) -> Vec<Fix> {
    (0..count)
        .map(|n| {
            let along_m = n as f64 * every_s;
            Fix {
                north_m: along_m * 0.6,
                east_m: along_m * 0.8,
                at_s: along_m,
                elevation_m: Some(800.0 + along_m / 10.0),
                heart_rate_bpm: None,
            }
        })
        .collect()
}

// The time of a fix as exporters write it; the walk starts at eight.
fn time(at_s: f64) -> String {
    let second = 8 * 3600 + at_s as i64;
    format!(
        "2025-06-{:02}T{:02}:{:02}:{:02}Z",
        14 + second / 86_400,
        second / 3600 % 24,
        second / 60 % 60,
        second % 60
    )
}

// The walk as a GPX file of the folder of the test.
fn gpx(test: &str, fixes: &[Fix]) -> PathBuf {
    let mut points = String::new();
    for fix in fixes {
        let latitude = START_LATITUDE_DEG + fix.north_m / M_PER_DEGREE;
        let longitude = START_LONGITUDE_DEG
            + fix.east_m / (M_PER_DEGREE * START_LATITUDE_DEG.to_radians().cos());
        write!(
            points,
            r#"<trkpt lat="{latitude:.7}" lon="{longitude:.7}">"#
        )
        .unwrap();
        if let Some(elevation_m) = fix.elevation_m {
            write!(points, "<ele>{elevation_m:.1}</ele>").unwrap();
        }
        write!(points, "<time>{}</time>", time(fix.at_s)).unwrap();
        if let Some(bpm) = fix.heart_rate_bpm {
            write!(points, "<extensions><hr>{bpm}</hr></extensions>").unwrap();
        }
        points.push_str("</trkpt>\n");
    }
    written(
        test,
        &format!("<gpx><trk><trkseg>\n{points}</trkseg></trk></gpx>\n"),
    )
}

fn written(test: &str, document: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("track_cleaning");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{test}.gpx"));
    fs::write(&file, document).unwrap();
    file
}

fn read(gpx: &Path) -> (Track, Vec<Notice>) {
    let notices = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&notices);
    let job = Job::new(move |event| {
        if let Event::Notice(notice) = event {
            heard.lock().unwrap().push(notice);
        }
    });
    let track = read_track(gpx, &TrackOptions::default(), None, &job).unwrap();
    let notices = notices.lock().unwrap().clone();
    (track, notices)
}

// The distance in metres to a tenth, the time in seconds, the stops in
// seconds and the notices of a walk.
fn cleaned(test: &str, fixes: &[Fix]) -> (f64, Option<f64>, Vec<f64>, Vec<String>) {
    let (track, notices) = read(&gpx(test, fixes));
    let tenths = (track.distance_m() * 10.0).round() / 10.0;
    (
        tenths,
        track.time_s(),
        track.stops_s(),
        notices
            .iter()
            .map(|notice| format!("{notice:.1?}"))
            .collect(),
    )
}

fn no_notices() -> Vec<String> {
    Vec::new()
}

// Moves the fixes from `from` on by the given metres and seconds.
fn shifted(fixes: &mut [Fix], from: usize, north_m: f64, east_m: f64, by_s: f64) {
    for fix in &mut fixes[from..] {
        fix.north_m += north_m;
        fix.east_m += east_m;
        fix.at_s += by_s;
    }
}

// The walk with `count` more fixes after fix `at`, standing there with
// the drift of a GPS: a metre or two around the place.
fn standing(mut fixes: Vec<Fix>, at: usize, count: usize, every_s: f64) -> Vec<Fix> {
    shifted(&mut fixes, at + 1, 0.0, 0.0, count as f64 * every_s);
    let here = fixes[at];
    let drift = |n: usize| Fix {
        north_m: here.north_m + (n * 7 % 5) as f64 - 2.0,
        east_m: here.east_m + (n * 3 % 5) as f64 - 2.0,
        at_s: here.at_s + (n + 1) as f64 * every_s,
        ..here
    };
    fixes.splice(at + 1..at + 1, (0..count).map(drift));
    fixes
}

#[test]
fn a_steady_walk_is_read_as_it_is() {
    assert_eq!(
        cleaned("steady", &walk(200, 5.0)),
        (993.8, Some(995.0), vec![], no_notices())
    );
}

#[test]
fn a_jump_off_the_track_and_back_is_left_out() {
    // One fix half a kilometre to the east, then up to five in a row.
    for run in [1, 5] {
        let mut fixes = walk(200, 5.0);
        for fix in &mut fixes[100..100 + run] {
            fix.east_m += 500.0;
        }
        let (distance_m, _, _, notices) = cleaned(&format!("spike-{run}"), &fixes);
        assert_eq!(
            (distance_m, notices),
            (993.8, vec![format!("SkippedSpikes {{ count: {run} }}")])
        );
    }
}

#[test]
fn six_fixes_away_are_a_way_there_and_back() {
    let mut fixes = walk(200, 5.0);
    for fix in &mut fixes[100..106] {
        fix.east_m += 500.0;
    }
    assert_eq!(
        cleaned("spike-6", &fixes),
        (1982.7, Some(995.0), vec![], no_notices())
    );
}

#[test]
fn a_jump_the_track_does_not_come_back_from_stays() {
    // A ferry, a tunnel: the track goes on from where it jumped to.
    let mut fixes = walk(200, 5.0);
    shifted(&mut fixes, 100, 0.0, 500.0, 0.0);
    assert_eq!(
        cleaned("jump-on", &fixes),
        (1492.3, Some(995.0), vec![], no_notices())
    );
}

#[test]
fn a_small_jump_and_back_stays() {
    let mut fixes = walk(200, 5.0);
    fixes[100].east_m += 20.0;
    assert_eq!(
        cleaned("small-jump", &fixes),
        (1024.3, Some(995.0), vec![], no_notices())
    );
}

#[test]
fn a_first_or_last_fix_from_somewhere_else_is_left_out() {
    let mut fixes = walk(200, 5.0);
    fixes[0].north_m -= 2000.0;
    assert_eq!(
        cleaned("far-first", &fixes).3,
        ["SkippedSpikes { count: 1 }"]
    );
    let mut fixes = walk(200, 5.0);
    fixes[199].north_m += 2000.0;
    assert_eq!(
        cleaned("far-last", &fixes).3,
        ["SkippedSpikes { count: 1 }"]
    );
}

// A ride of `count` fixes, one a second, 20 m apart to the north-east. A
// jump there is far from 160 m on, and impossibly fast from 111 m on.
fn ride(count: usize) -> Vec<Fix> {
    let mut fixes = walk(count, 20.0);
    for (second, fix) in fixes.iter_mut().enumerate() {
        fix.at_s = second as f64;
    }
    fixes
}

// The fix moved across the ride, 131 m from the fixes around it.
fn aside(fix: &mut Fix) {
    fix.north_m += 104.0;
    fix.east_m -= 78.0;
}

#[test]
fn a_jump_too_fast_both_ways_is_left_out_though_it_is_not_far() {
    let mut fixes = ride(200);
    aside(&mut fixes[100]);
    assert_eq!(
        cleaned("fast-spike", &fixes).3,
        ["SkippedSpikes { count: 1 }"]
    );
    // A second more on the way there or on the way back: only one way is
    // too fast.
    for slow in [100, 101] {
        let mut fixes = ride(200);
        aside(&mut fixes[100]);
        shifted(&mut fixes, slow, 0.0, 0.0, 1.0);
        assert_eq!(
            cleaned(&format!("fast-one-way-{slow}"), &fixes).3,
            no_notices()
        );
    }
}

#[test]
fn a_first_or_last_fix_the_track_left_too_fast_is_left_out() {
    for end in [0, 199] {
        let mut fixes = ride(200);
        aside(&mut fixes[end]);
        assert_eq!(
            cleaned(&format!("fast-end-{end}"), &fixes).3,
            ["SkippedSpikes { count: 1 }"]
        );
    }
    // A second more on the way: no longer too fast.
    for (end, slow) in [(0, 1), (199, 199)] {
        let mut fixes = ride(200);
        aside(&mut fixes[end]);
        shifted(&mut fixes, slow, 0.0, 0.0, 1.0);
        assert_eq!(cleaned(&format!("slow-end-{end}"), &fixes).3, no_notices());
    }
    // Two steps in a row too fast are how the track starts or ends, not one
    // fix from somewhere else.
    for (end, steps) in [("start", [1, 2]), ("end", [198, 199])] {
        let mut fixes = ride(200);
        for step in steps {
            shifted(&mut fixes, step, 66.0, 88.0, 0.0);
        }
        assert_eq!(cleaned(&format!("fast-{end}"), &fixes).3, no_notices());
    }
}

#[test]
fn standing_for_two_minutes_is_a_stop_and_adds_no_distance() {
    let fixes = standing(walk(200, 5.0), 100, 24, 5.0);
    assert_eq!(
        cleaned("stop", &fixes),
        (993.3, Some(1115.0), vec![105.0], no_notices())
    );
}

#[test]
fn standing_for_half_a_minute_is_no_stop() {
    let fixes = standing(walk(200, 5.0), 100, 6, 5.0);
    assert_eq!(
        cleaned("short-stop", &fixes),
        (1016.6, Some(1025.0), vec![], no_notices())
    );
}

#[test]
fn standing_at_the_start_or_the_end_is_not_a_stop_on_the_way() {
    let fixes = standing(walk(200, 5.0), 0, 24, 5.0);
    assert_eq!(
        cleaned("stop-first", &fixes),
        (993.3, Some(1115.0), vec![], no_notices())
    );
    let fixes = standing(walk(200, 5.0), 199, 24, 5.0);
    assert_eq!(
        cleaned("stop-last", &fixes),
        (993.8, Some(1115.0), vec![], no_notices())
    );
}

#[test]
fn a_few_steps_in_the_middle_of_a_stop_do_not_split_it() {
    // Two minutes standing, fifteen seconds of walking, two minutes standing.
    let fixes = standing(standing(walk(200, 5.0), 103, 24, 5.0), 100, 24, 5.0);
    assert_eq!(
        cleaned("stop-with-steps", &fixes),
        (973.9, Some(1235.0), vec![240.0], no_notices())
    );
}

#[test]
fn walking_back_and_forth_is_not_a_stop() {
    // Ten minutes of legs of 17.5 m, each in 25 s: over a minute the walk
    // stays in its place, and so it does over one half of some minutes,
    // but not over both for long.
    let mut fixes = walk(200, 5.0);
    shifted(&mut fixes, 101, 0.0, 0.0, 600.0);
    let here = fixes[100];
    let pace = |second: usize| {
        let in_round_s = (second % 50) as f64;
        Fix {
            north_m: here.north_m + 0.7 * in_round_s.min(50.0 - in_round_s),
            at_s: here.at_s + second as f64,
            ..here
        }
    };
    fixes.splice(101..101, (1..=600).map(pace));
    assert_eq!(
        cleaned("back-and-forth", &fixes),
        (1391.4, Some(1595.0), vec![558.0], no_notices())
    );
}

#[test]
fn a_stop_reaches_as_far_as_its_drift() {
    // Three minutes standing, and then away slowly: half a minute at a
    // fifth of the pace, which is no stop any more once it leaves the drift.
    let mut fixes = standing(walk(200, 5.0), 100, 36, 5.0);
    shifted(&mut fixes, 137, 0.0, 0.0, 30.0);
    let here = fixes[100];
    let away = |n: usize| Fix {
        north_m: here.north_m + 0.6 * n as f64,
        east_m: here.east_m + 0.8 * n as f64,
        at_s: here.at_s + 180.0 + 5.0 * n as f64,
        ..here
    };
    fixes.splice(137..137, (1..=6).map(away));
    assert_eq!(cleaned("stop-slowly-left", &fixes).0, 992.9);
    // A fix thrown 25 m out of the drift: the way there and back counts.
    let mut fixes = standing(walk(200, 5.0), 100, 36, 5.0);
    fixes[120].north_m += 25.0;
    assert_eq!(cleaned("stop-with-a-thrown-fix", &fixes).0, 1051.7);
}

#[test]
fn a_stop_ends_where_the_recording_jumps_to_another_one() {
    // Two minutes standing, the watch paused for ten, two minutes standing
    // 60 m further on.
    let mut fixes = standing(standing(walk(200, 5.0), 101, 24, 5.0), 100, 24, 5.0);
    shifted(&mut fixes, 125, 36.0, 48.0, 600.0);
    assert_eq!(
        cleaned("stop-jump-stop", &fixes),
        (988.3, Some(1835.0), vec![830.0], no_notices())
    );
}

#[test]
fn a_pause_of_the_recording_adds_time_and_no_distance() {
    // The watch paused for ten minutes and went on from the same place:
    // a stop. Then it paused again and went on from 300 m away: that way
    // counts, and it is no stop.
    let mut fixes = walk(200, 5.0);
    shifted(&mut fixes, 100, 0.0, 0.0, 600.0);
    assert_eq!(
        cleaned("pause", &fixes),
        (988.9, Some(1595.0), vec![615.0], no_notices())
    );
    shifted(&mut fixes, 150, 180.0, 240.0, 600.0);
    assert_eq!(
        cleaned("pause-moved", &fixes),
        (1288.5, Some(2195.0), vec![615.0], no_notices())
    );
}

// Whether the walk with a heart rate at the fixes chosen has one to show,
// and the notices.
fn heart_rate(test: &str, has_reading: impl Fn(usize) -> bool) -> (bool, Vec<String>) {
    let mut fixes = walk(200, 5.0);
    for (n, fix) in fixes.iter_mut().enumerate() {
        fix.heart_rate_bpm = has_reading(n).then_some(120.0 + (n % 10) as f64);
    }
    let (track, notices) = read(&gpx(test, &fixes));
    (
        track.has_heart_rate(),
        notices.iter().map(|notice| format!("{notice:?}")).collect(),
    )
}

#[test]
fn a_heart_rate_is_shown_when_it_covers_a_fifth_of_the_route() {
    assert_eq!(heart_rate("hr-all", |_| true), (true, no_notices()));
    assert_eq!(heart_rate("hr-none", |_| false), (false, no_notices()));
    // Fewer than a fifth of the fixes have a reading: no heart rate, and
    // nothing to say about it.
    assert_eq!(heart_rate("hr-few", |n| n < 39), (false, no_notices()));
    // A quarter of the fixes in one stretch covers a quarter of the route.
    assert_eq!(heart_rate("hr-quarter", |n| n < 50), (true, no_notices()));
    // Every twelfth fix has a reading, a minute apart: the gaps are filled.
    assert_eq!(
        heart_rate("hr-minute", |n| n % 12 == 0 || n < 30),
        (true, no_notices())
    );
    // Four readings in a row every 80 s, on nine tenths of the walk: a
    // quarter of the fixes, but the gaps of 65 s are too long to fill, and
    // what is left covers less than a fifth of the route.
    assert_eq!(
        heart_rate("hr-groups", |n| n % 16 < 4 && n < 180),
        (false, vec!["SparseHeartRate".to_owned()])
    );
}

// The ascent in metres to a tenth and the notices of a walk of 3 km,
// climbing half a metre a fix, with the elevation of some fixes changed.
fn elevation(test: &str, change: impl Fn(usize, f64) -> Option<f64>) -> (Option<f64>, Vec<String>) {
    let mut fixes = walk(600, 5.0);
    for (n, fix) in fixes.iter_mut().enumerate() {
        fix.elevation_m = change(n, 800.0 + n as f64 / 2.0);
    }
    let (track, notices) = read(&gpx(test, &fixes));
    let ascent_m = track.ascent_m().map(|m| (m * 10.0).round() / 10.0);
    (
        ascent_m,
        notices
            .iter()
            .map(|notice| format!("{notice:.1?}"))
            .collect(),
    )
}

#[test]
fn the_ascent_is_that_of_the_elevation_in_the_file_without_its_placeholders() {
    let unusable = |why: &str| (None, vec![format!("UnusableElevation({why})")]);
    assert_eq!(
        elevation("ele-all", |_, m| Some(m)),
        (Some(298.3), no_notices())
    );
    // Placeholders and gaps over up to 200 m of the track are filled from
    // the fixes around them: 37 fixes missing are 190 m, 41 are 210 m.
    let placeholders = |n: usize, m: f64| Some(if n % 20 == 7 { -20_000.0 } else { m });
    assert_eq!(
        elevation("ele-placeholder", placeholders),
        (Some(298.3), no_notices())
    );
    let without =
        |gap: std::ops::Range<usize>| move |n: usize, m: f64| (!gap.contains(&n)).then_some(m);
    assert_eq!(
        elevation("ele-gap-190", without(100..137)),
        (Some(298.3), no_notices())
    );
    assert_eq!(
        elevation("ele-gap-210", without(100..141)),
        unusable("Gap { length_m: 210.0 }")
    );
    assert_eq!(
        elevation("ele-gap-first", without(0..41)),
        unusable("Gap { length_m: 205.0 }")
    );
    assert_eq!(
        elevation("ele-gap-last", without(559..600)),
        unusable("Gap { length_m: 205.0 }")
    );
    // An elevation at nine fixes in ten is too few.
    assert_eq!(
        elevation("ele-sparse", |n, m| (n % 10 != 0).then_some(m)),
        unusable("Sparse { percent: 90 }")
    );
    assert_eq!(
        elevation("ele-flat", |_, _| Some(812.0)),
        unusable("Flat { elevation_m: 812.0 }")
    );
    // A metre up and down at every fix is noise: no ascent.
    assert_eq!(
        elevation("ele-noise", |n, _| Some(800.0 + (n % 2) as f64)),
        (Some(0.0), no_notices())
    );
}

// The time in seconds of a track of two fixes 300 m apart with the given
// times, and the notices of reading it.
fn between(test: &str, first: &str, second: &str) -> (Option<f64>, Vec<String>) {
    let document = format!(
        r#"<gpx><trk><trkseg><trkpt lat="49.5" lon="20.0"><time>{first}</time></trkpt>
<trkpt lat="49.502" lon="20.003"><time>{second}</time></trkpt></trkseg></trk></gpx>"#
    );
    let (track, notices) = read(&written(test, &document));
    (
        track.time_s(),
        notices
            .iter()
            .map(|notice| format!("{notice:.1?}"))
            .collect(),
    )
}

#[test]
fn times_are_read_as_exporters_write_them() {
    let read = |test: &str, first: &str, second: &str| between(test, first, second).0;
    assert_eq!(
        read("time-plain", "2025-06-14T08:00:00Z", "2025-06-14T08:05:00Z"),
        Some(300.0)
    );
    assert_eq!(
        read(
            "time-fraction",
            "2025-06-14T08:00:00.250Z",
            "2025-06-14T08:00:10,75Z"
        ),
        Some(10.5)
    );
    assert_eq!(
        read(
            "time-offsets",
            "2025-06-14T10:00:00+02:00",
            "2025-06-14T03:05:00-0500"
        ),
        Some(300.0)
    );
    assert_eq!(
        read(
            "time-hours-only",
            "2025-06-14T10:00:00+02",
            "2025-06-14 08:05Z"
        ),
        Some(300.0)
    );
    assert_eq!(
        read(
            "time-no-zone",
            "2025-06-14t08:00:00",
            "2025-06-14T08:05:00z"
        ),
        Some(300.0)
    );
    // Over the end of a month, of a leap February, of a February in a
    // century that is not a leap year, and of a year.
    assert_eq!(
        read("time-april", "2025-04-30T23:59:50Z", "2025-05-01T00:00:10Z"),
        Some(20.0)
    );
    assert_eq!(
        read("time-leap", "2024-02-28T23:59:50Z", "2024-03-01T00:00:10Z"),
        Some(86_420.0)
    );
    assert_eq!(
        read(
            "time-no-leap",
            "2100-02-28T23:59:50Z",
            "2100-03-01T00:00:10Z"
        ),
        Some(20.0)
    );
    assert_eq!(
        read(
            "time-leap-400",
            "2000-02-28T23:59:50Z",
            "2000-03-01T00:00:10Z"
        ),
        Some(86_420.0)
    );
    assert_eq!(
        read("time-year", "2025-12-31T23:59:50Z", "2026-01-01T00:00:10Z"),
        Some(20.0)
    );
}

#[test]
fn a_time_that_is_no_time_is_not_read() {
    // With one of its two times unusable, half the points are timed: too
    // few to keep the times.
    let few = vec!["FewTimes { percent: 50 }".to_owned()];
    for (test, not_a_time) in [
        ("time-day-30", "2025-02-30T08:00:00Z"),
        ("time-leap-day", "2025-02-29T08:00:00Z"),
        ("time-month-13", "2025-13-01T08:00:00Z"),
        ("time-hour-24", "2025-06-14T24:00:00Z"),
        ("time-minute-60", "2025-06-14T08:60:00Z"),
        ("time-second-60", "2025-06-14T08:00:60Z"),
        ("time-year-1", "0001-01-01T00:00:00Z"),
        ("time-year-9999", "9999-12-31T23:59:59Z"),
        ("time-offset-colon", "2025-06-14T08:00:00+02:"),
        ("time-offset-day", "2025-06-14T08:00:00+24:00"),
        ("time-date-only", "2025-06-14"),
        ("time-words", "this morning"),
    ] {
        assert_eq!(
            between(test, "2025-06-14T08:00:00Z", not_a_time),
            (None, few.clone()),
            "{not_a_time}"
        );
    }
}

#[test]
fn times_from_before_2000_are_taken_for_made_up() {
    let starts_in = |year: i64| {
        (
            None,
            vec![format!("MadeUpTimes(StartsIn {{ year: {year} }})")],
        )
    };
    assert_eq!(
        between("year-1999", "1999-12-31T23:59:00Z", "1999-12-31T23:59:59Z"),
        starts_in(1999)
    );
    assert_eq!(
        between("year-1970", "1970-01-01T00:00:00Z", "1970-01-01T00:05:00Z"),
        starts_in(1970)
    );
    assert_eq!(
        between("year-1968", "1968-02-29T12:00:00Z", "1968-02-29T12:05:00Z"),
        starts_in(1968)
    );
    assert_eq!(
        between("year-2000", "2000-01-01T00:00:00Z", "2000-01-01T00:05:00Z"),
        (Some(300.0), no_notices())
    );
}
