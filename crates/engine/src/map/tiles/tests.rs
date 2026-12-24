// SPDX-License-Identifier: GPL-3.0-or-later

#![expect(clippy::unwrap_used, reason = "a panic is how a test fails")]

use std::io::Cursor;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use image::{ImageFormat, Rgb, RgbImage};

use super::tile::tile_url;
use super::{Layer, Tiled, tiled};
use crate::map::sources::{self, Source};
use crate::net::{Refusal, Request, fetch, has_failed, remember_failure};
use crate::projection::Projection;
use crate::view::View;
use crate::{Event, FrameSize, Job, MapNotice, Network, Notice, SourceTrouble};
use server::{Asked, Reply, Server};

#[path = "../../../tests/server/mod.rs"]
#[expect(dead_code, reason = "the tests of the whole map use the rest")]
mod server;

const WHITE: [u8; 3] = [255; 3];
const RED: [u8; 3] = [200, 0, 0];
const GREEN: [u8; 3] = [0, 200, 0];
const GROUND: [u8; 3] = [120, 90, 60];

// A tile with one colour on the left and one on the right.
fn split_tile(left: [u8; 3], right: [u8; 3], at: u32) -> Vec<u8> {
    let tile = RgbImage::from_fn(256, 256, |x, _| Rgb(if x < at { left } else { right }));
    let mut png = Cursor::new(Vec::new());
    tile.write_to(&mut png, ImageFormat::Png).unwrap();
    png.into_inner()
}

// A server of such tiles.
fn halves(left: [u8; 3], right: [u8; 3]) -> Server {
    let tile = split_tile(left, right, 128);
    Server::start(move |_| Reply::with(tile.clone()))
}

fn source(server: &Server, credit: &str) -> Source {
    let mut source = sources::own(&format!("{}/{{z}}/{{x}}/{{y}}", server.address));
    source.credit = credit.into();
    source
}

fn asked(test: &str, sources: &[Source]) -> (Result<Option<Tiled>, SourceTrouble>, Vec<Notice>) {
    asked_beyond(test, sources, &[])
}

// The same with the photos of other countries for the holes that stay.
fn asked_beyond(
    test: &str,
    sources: &[Source],
    beyond_border: &[Source],
) -> (Result<Option<Tiled>, SourceTrouble>, Vec<Notice>) {
    let cache = std::env::temp_dir().join(format!("gpxfilm-{test}-{}", std::process::id()));
    let projection = Projection::of_track(&[46.6, 46.62]);
    let route = [projection.point(46.6, 12.3), projection.point(46.62, 12.31)];
    let size = FrameSize {
        width: 320,
        height: 180,
    };
    let notices = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&notices);
    let job = Job::new(move |event| {
        if let Event::Notice(notice) = event {
            heard.lock().unwrap().push(notice);
        }
    });
    let view = View::of_route(&route, projection, size);
    let network = Network::new(cache.clone());
    let mut found = tiled(sources, &view, &network, &job).unwrap();
    if let Ok(Some(found)) = &mut found {
        found
            .fill_from(beyond_border, &view, &network, &job)
            .unwrap();
    }
    // A test whose servers all refuse keeps nothing.
    let _ = std::fs::remove_dir_all(cache);
    (found, notices.lock().unwrap().clone())
}

#[test]
fn the_next_source_fills_the_holes_of_the_first() {
    let (half, whole) = (halves(RED, WHITE), halves(GREEN, GREEN));
    let sources = [source(&half, "half"), source(&whole, "whole")];
    // The first source covers less, so the second one is the base.
    let tiled = asked("base", &sources).0.unwrap().unwrap();
    assert_eq!(tiled.credits, ["whole"]);
    // Two halves make a whole.
    let other_half = halves(WHITE, GREEN);
    let sources = [source(&half, "half"), source(&other_half, "other half")];
    let tiled = asked("fill", &sources).0.unwrap().unwrap();
    assert_eq!(tiled.credits, ["half", "other half"]);
    let has = |of: usize| tiled.picture.iter().any(|pixel| pixel[of] > 0.75);
    assert!(has(0) && has(1));
}

#[test]
fn a_photo_that_ends_in_a_hole_keeps_its_brightness_there() {
    let green = [0.0, 0.8, 0.0];
    let mut tiled = Tiled {
        picture: vec![[0.0; 3]; 4],
        hole: Some(vec![1.0; 4]),
        credits: Vec::new(),
    };
    let half_there = Layer {
        picture: vec![green; 4],
        hole: Some(vec![0.5; 4]),
        empty_share: 0.5,
        missing: 0,
        tiles: 1,
    };
    assert!(tiled.fill(&half_there));
    // The other half comes from what is laid under the hole.
    assert!(tiled.picture[0][1] > 0.79 && tiled.hole == Some(vec![0.5; 4]));
}

// A server whose tiles, saved as JPEG, have a photo of the ground with a patch
// of snow. The photo ends in `around` at a slanting border.
fn bordered(around: [u8; 3]) -> Server {
    let tile = RgbImage::from_fn(256, 256, |x, y| {
        let is_snow = (100..120).contains(&x) && (120..140).contains(&y);
        Rgb(match x + y.abs_diff(128) / 3 {
            180.. => around,
            _ if is_snow => WHITE,
            _ => GROUND,
        })
    });
    let mut jpeg = Cursor::new(Vec::new());
    tile.write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
    Server::start(move |_| Reply::with(jpeg.get_ref().clone()))
}

#[test]
fn a_photo_ends_without_the_white_or_the_black_around_it() {
    let shown = |around| {
        let photo = bordered(around);
        asked("edge", &[source(&photo, "photo")])
            .0
            .unwrap()
            .unwrap()
    };
    let snow = |tiled: &Tiled| tiled.picture.iter().filter(|pixel| pixel[1] > 0.9).count();
    let without_border = shown(GROUND);
    assert!(without_border.hole.is_none() && snow(&without_border) > 100);
    for around in [WHITE, [0; 3]] {
        let tiled = shown(around);
        assert_eq!(snow(&tiled), snow(&without_border));
        // Under the soft edge of the hole there is only ground.
        for (pixel, hole) in tiled.picture.iter().zip(tiled.hole.as_ref().unwrap()) {
            let as_ground = pixel
                .iter()
                .zip(GROUND)
                .all(|(value, ground)| (value * 255.0 - f32::from(ground)).abs() < 40.0);
            let is_edge = (0.01..0.99).contains(hole);
            assert!(as_ground || !is_edge, "{pixel:?} {hole}");
        }
    }
}

#[test]
fn a_source_that_is_down_is_passed_over_unless_it_may_fill_a_hole() {
    let refusing = Server::start(|_| Reply::error(403));
    let (half, whole) = (halves(RED, WHITE), halves(GREEN, GREEN));
    let trouble = SourceTrouble {
        source: "down".into(),
        missing: 0,
        tiles: 0,
    };
    let sources = [source(&refusing, "down"), source(&whole, "whole")];
    let (found, notices) = asked("down", &sources);
    assert_eq!(found.unwrap().unwrap().credits, ["whole"]);
    assert_eq!(
        notices,
        [Notice::Map(MapNotice::SourcePassedOver {
            trouble: trouble.clone(),
            used: "whole".into()
        })]
    );
    let sources = [source(&half, "half"), source(&refusing, "down")];
    assert_eq!(asked("hole", &sources).0.err(), Some(trouble));
}

// The column of a tile asked for.
fn column(asked: &Asked) -> u32 {
    asked.path.split('/').nth(2).unwrap().parse().unwrap()
}

#[test]
fn photos_beyond_a_border_fill_only_the_holes() {
    // The country of the track ends just inside the last column of tiles.
    let columns = halves(RED, RED);
    let _ = asked("columns", &[source(&columns, "columns")]);
    let last = columns.asked().iter().map(column).max().unwrap();
    let (red, white) = (split_tile(RED, RED, 0), split_tile(RED, WHITE, 4));
    let own = Server::start(move |asked| {
        Reply::with(if column(asked) == last {
            white.clone()
        } else {
            red.clone()
        })
    });
    let own = [source(&own, "own")];
    let alone = asked("alone", &own).0.unwrap().unwrap();
    let hole = alone.hole.as_ref().unwrap();

    // Bright snow, which a hole next to it would take for the white around a
    // photo.
    let neighbour = halves([240; 3], [240; 3]);
    let (both, notices) = asked_beyond("beyond", &own, &[source(&neighbour, "neighbour")]);
    let both = both.unwrap().unwrap();
    assert_eq!(both.credits, ["own", "neighbour"]);
    assert!(both.hole.is_none() && notices.is_empty());
    for ((pixel, before), hole) in both.picture.iter().zip(&alone.picture).zip(hole) {
        let is_same = pixel
            .iter()
            .zip(before)
            .all(|(now, before)| (now - before).abs() < 1e-6);
        assert!(*hole > 0.0 || is_same);
        assert!(*hole < 1.0 || pixel[1] > 0.9);
    }
    let asked = neighbour.asked();
    assert!(!asked.is_empty() && asked.iter().all(|asked| column(asked) == last));

    // A neighbour that is down changes nothing.
    let refusing = Server::start(|_| Reply::error(403));
    let (found, notices) = asked_beyond("beyond-down", &own, &[source(&refusing, "down")]);
    let found = found.unwrap().unwrap();
    assert!(found.picture == alone.picture && found.hole == alone.hole);
    assert_eq!(found.credits, ["own"]);
    let trouble = SourceTrouble {
        source: "down".into(),
        missing: 0,
        tiles: 0,
    };
    let expected = Notice::Map(MapNotice::GapsFilledElsewhere { trouble });
    assert_eq!(notices, [expected]);

    // Nor is one asked when there is no hole.
    let (whole, idle) = (halves(RED, RED), halves(GREEN, GREEN));
    let _ = asked_beyond(
        "no-hole",
        &[source(&whole, "own")],
        &[source(&idle, "idle")],
    );
    assert!(idle.asked().is_empty());
}

#[test]
fn a_neighbour_that_fails_is_asked_once_and_not_again_for_some_time() {
    let half = halves(RED, WHITE);
    let own = [source(&half, "own")];
    let alone = asked("neighbour-alone", &own).0.unwrap().unwrap();
    // One answers with an error, the other only after half a minute. The film
    // does not wait for that; how long it takes itself depends on the computer.
    let longest = Duration::from_secs(25);
    for (test, reply) in [
        (
            "neighbour-503",
            (|_| Reply::error(503)) as fn(&Asked) -> Reply,
        ),
        ("neighbour-silent", |_| Reply::silence()),
    ] {
        let server = Server::start(reply);
        // The second time is another film with another cache.
        for _ in 0..2 {
            let started = Instant::now();
            let (found, notices) = asked_beyond(test, &own, &[source(&server, "down")]);
            assert!(started.elapsed() < longest, "{test}");
            let found = found.unwrap().unwrap();
            assert!(found.picture == alone.picture && found.credits == ["own"]);
            assert!(matches!(
                notices[..],
                [Notice::Map(MapNotice::GapsFilledElsewhere { .. })]
            ));
            assert_eq!(server.asked().len(), 1, "{test}");
        }
    }
}

#[test]
fn a_failure_is_remembered_for_ten_minutes_for_the_whole_server() {
    let ago = |minutes| Instant::now() - Duration::from_mins(minutes);
    remember_failure("https://nine.example/a?x", ago(9));
    remember_failure("https://ten.example/a?x", ago(10));
    assert!(has_failed("https://nine.example/b"));
    assert!(!has_failed("https://ten.example/a?x"));
    assert!(!has_failed("https://other.example/a?x"));
}

#[test]
fn a_slow_answer_is_waited_for_and_a_silent_server_is_not() {
    let longest_silence = Duration::from_millis(600);
    let got = |reply: fn() -> Reply| {
        let server = Server::start(move |_| reply());
        let request = Request {
            url: &server.address,
            query: None,
            timeout_s: 20,
            longest_silence: Some(longest_silence),
            tries: 1,
        };
        fetch(&request, &Job::new(|_| {})).unwrap()
    };
    // Eight parts, in all twice as long as a silence may be.
    let slow = got(|| Reply::slow([7; 80], Duration::from_millis(150)));
    assert_eq!(slow, Ok(vec![7; 80]));
    // Nothing at all, and nothing after the start.
    for silent in [Reply::silence as fn() -> Reply, || {
        Reply::slow([7; 80], Duration::from_secs(5))
    }] {
        assert!(matches!(got(silent), Err(Refusal::NoAnswer { .. })));
    }
}

#[test]
fn an_address_is_filled_in_the_way_its_server_counts() {
    for (template, tile_px, expected) in [
        (
            "https://{s}.x/{z}/{x}/{y}.png",
            256,
            "https://b.x/5/17/11.png",
        ),
        ("https://x/{zoom}/{x}/{-y}", 256, "https://x/5/17/20"),
        (
            "https://{switch:t1,t2}.x/{z}/{x}/{y}",
            256,
            "https://t1.x/5/17/11",
        ),
        (
            "https://x?b={bbox}&s={width},{height}&p={proj}",
            512,
            "https://x?b=1252344.271,5009377.086,2504688.543,6261721.357&s=512,512&p=EPSG:3857",
        ),
    ] {
        assert_eq!(tile_url(template, 5, 17, 11, tile_px), expected);
    }
}
