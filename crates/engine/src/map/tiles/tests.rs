// SPDX-License-Identifier: GPL-3.0-or-later

#![expect(clippy::unwrap_used, reason = "a panic is how a test fails")]

use std::io::Cursor;
use std::sync::{Arc, Mutex};

use image::{ImageFormat, Rgb, RgbImage};

use super::tile::tile_url;
use super::{Tiled, tiled};
use crate::map::sources::{self, Source};
use crate::projection::Projection;
use crate::view::View;
use crate::{Event, FrameSize, Job, MapNotice, Network, Notice, SourceTrouble};
use server::{Reply, Server};

#[path = "../../../tests/server/mod.rs"]
#[expect(dead_code, reason = "the tests of the whole map use the rest")]
mod server;

const WHITE: [u8; 3] = [255; 3];
const RED: [u8; 3] = [200, 0, 0];
const GREEN: [u8; 3] = [0, 200, 0];

// A server whose tiles have one colour on the left and one on the right.
fn halves(left: [u8; 3], right: [u8; 3]) -> Server {
    let tile = RgbImage::from_fn(256, 256, |x, _| Rgb(if x < 128 { left } else { right }));
    let mut png = Cursor::new(Vec::new());
    tile.write_to(&mut png, ImageFormat::Png).unwrap();
    Server::start(move |_| Reply::with(png.get_ref().clone()))
}

fn source(server: &Server, credit: &str) -> Source {
    let mut source = sources::own(&format!("{}/{{z}}/{{x}}/{{y}}", server.address));
    source.credit = credit.into();
    source
}

fn asked(test: &str, sources: &[Source]) -> (Result<Option<Tiled>, SourceTrouble>, Vec<Notice>) {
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
    let found = tiled(sources, &view, &Network::new(cache.clone()), &job).unwrap();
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
