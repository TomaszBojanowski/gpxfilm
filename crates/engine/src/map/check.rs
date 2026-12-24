// SPDX-License-Identifier: GPL-3.0-or-later

// Whether the services the engine downloads from answer with sensible
// data: one small question to each, asked the way the film asks.

use std::ops::ControlFlow;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use rayon::prelude::*;

use super::osm::{self, Feature, host};
use super::sources::{self, AERIAL, Source};
use super::terrain;
use super::tiles::{self, Got, Tile};
use crate::projection::Projection;
use crate::view::View;
use crate::{Error, Event, FrameSize, Job, MapNotice, Network, Notice, Unanswered};

// The place the questions are about: from the summit of Kasprowy Wierch
// (1987 m) down to the Murowaniec hut, in the Polish Tatras.
const SUMMIT: (f64, f64) = (49.23181, 19.98159);
const HUT: (f64, f64) = (49.24340, 20.00710);
const PEAKS_RADIUS_M: u32 = 3000;
const PLACES_RADIUS_M: u32 = 10_000;
const TILE_ZOOM: u8 = 15;
// A picture whose values differ less than this shows nothing.
const EVEN_PICTURE: f64 = 4.0;

/// What one service answered.
pub struct SourceCheck {
    /// The service.
    pub name: String,
    /// How long the answer took, in seconds.
    pub took_s: f64,
    /// What it said, or what was wrong with it.
    pub result: Result<String, String>,
}

type Answer = Result<Result<String, String>, Error>;

/// Asks every service the engine downloads from one small question, live,
/// and gives each answer to `report` as it comes. A service that fails is
/// asked once more. The cache of `network` must be an empty folder: an
/// answer kept there would not come from the service. When `report` breaks,
/// no more of them are asked.
pub fn check_sources(network: &Network, mut report: impl FnMut(&SourceCheck) -> ControlFlow<()>) {
    // The answers come one by one, and the last one is no reason to stop.
    let _ = ask_all(network, &mut report);
}

fn ask_all(
    network: &Network,
    report: &mut impl FnMut(&SourceCheck) -> ControlFlow<()>,
) -> ControlFlow<()> {
    let mut ask = |name: String, question: &dyn Fn(&Network, &Job) -> Answer| {
        let start = Instant::now();
        let mut first = None;
        let result = loop {
            let try_folder = if first.is_none() { "first" } else { "second" };
            let empty = Network {
                cache: network.cache.join(&name).join(try_folder),
                unanswered: Unanswered::default(),
                ..network.clone()
            };
            match (answer(&empty, question), first) {
                (Ok(answer), None) => break Ok(answer),
                (Ok(answer), Some(why)) => {
                    break Ok(format!("{answer}  (on the second try; the first: {why})"));
                }
                (Err(why), None) => first = Some(why),
                (Err(why), Some(_)) => break Err(why),
            }
        };
        report(&SourceCheck {
            name,
            took_s: start.elapsed().as_secs_f64(),
            result,
        })
    };
    ask(format!("terrain: {}", host(&network.terrain)), &elevation)?;
    for source in [sources::topo(), sources::satellite()] {
        ask(format!("map: {}", host(&source.url)), &|network, job| {
            tile(&source, SUMMIT, network, job)
        })?;
    }
    for aerial in AERIAL {
        let source = aerial.source();
        ask(
            format!("aerial {}: {}", aerial.country, host(&source.url)),
            &|network, job| tile(&source, aerial.probe, network, job),
        )?;
    }
    for server in &network.overpass {
        ask(
            format!("Overpass peaks: {}", host(server)),
            &|network, job| {
                let network = Network {
                    overpass: vec![server.clone()],
                    ..network.clone()
                };
                peaks(&network, job)
            },
        )?;
    }
    ask("Overpass places".into(), &settlements)?;
    ask("Overpass map features".into(), &map_features)?;
    ask(
        format!("Nominatim: {}", host(&network.nominatim)),
        &place_name,
    )
}

/// Asks every source of aerial photos for one tile, all at once. The cache
/// of `network` must be an empty folder.
#[must_use]
pub fn check_aerial(network: &Network) -> Vec<SourceCheck> {
    AERIAL
        .par_iter()
        .map(|aerial| {
            let start = Instant::now();
            let source = aerial.source();
            let result = answer(network, &|network, job| {
                tile(&source, aerial.probe, network, job)
            });
            SourceCheck {
                name: format!("{}  {}", aerial.country, aerial.credit()),
                took_s: start.elapsed().as_secs_f64(),
                result,
            }
        })
        .collect()
}

// The answer to a question. What the engine told the user meanwhile, such
// as why a server of Overpass failed, is the reason for a missing answer.
fn answer(
    network: &Network,
    question: &dyn Fn(&Network, &Job) -> Answer,
) -> Result<String, String> {
    let said = Arc::new(Mutex::new(None));
    let heard = Arc::clone(&said);
    let job = Job::new(move |event| {
        if let Event::Notice(Notice::Map(MapNotice::OverpassFailed { reason, .. })) = event {
            *heard.lock().unwrap_or_else(PoisonError::into_inner) = Some(reason);
        }
    });
    let answer = question(network, &job).unwrap_or_else(|error| Err(error.to_string()));
    let reason = said.lock().unwrap_or_else(PoisonError::into_inner).take();
    answer.map_err(|why| reason.unwrap_or(why))
}

fn elevation(network: &Network, job: &Job) -> Answer {
    let along = terrain::elevation_along_m(&[SUMMIT.0], &[SUMMIT.1], network, job)?;
    Ok(match along {
        Ok(Some(along)) if (1850.0..2050.0).contains(&along[0]) => Ok(format!(
            "{:.0} m at the summit of Kasprowy Wierch",
            along[0]
        )),
        Ok(along) => Err(format!(
            "{:?} m at the summit of Kasprowy Wierch (1987 m)",
            along.unwrap_or_default()
        )),
        Err(refusal) => Err(refusal.to_string()),
    })
}

// One tile at a place: a whole picture that shows something.
fn tile(
    source: &Source,
    (latitude, longitude): (f64, f64),
    network: &Network,
    job: &Job,
) -> Answer {
    let zoom = source.max_zoom.min(TILE_ZOOM);
    let across_world = f64::from(1_u32 << zoom);
    let down = latitude.to_radians().tan().asinh() / std::f64::consts::PI;
    let at = (
        ((longitude + 180.0) / 360.0 * across_world) as i64,
        ((1.0 - down) / 2.0 * across_world) as i64,
    );
    let ask = |tile_px| tiles::tile(source, zoom, tile_px, at, network, job, None);
    let mut tile_px = tiles::tile_px(source);
    let mut got = ask(tile_px)?;
    if let Got::OtherSize(other_px) = got {
        tile_px = other_px;
        got = ask(tile_px)?;
    }
    Ok(match got {
        Got::Tile(tile) if spread(&tile) > EVEN_PICTURE => {
            Ok(format!("{tile_px}x{tile_px} px, zoom {zoom}"))
        }
        Got::Tile(_) => Err("an even picture that shows nothing".into()),
        Got::NoData => Err("no data at the place asked about".into()),
        Got::OtherSize(_) => Err("tiles of a size that changes".into()),
        Got::Failed(failure) if failure.silent => Err("no answer".into()),
        Got::Failed(_) => Err("an error, or something else than a picture".into()),
    })
}

// The standard deviation of the values of a picture.
fn spread(tile: &Tile) -> f64 {
    let values = || tile.pixels.iter().flatten().map(|value| f64::from(*value));
    let count = values().count() as f64;
    let mean = values().sum::<f64>() / count;
    (values().map(|value| (value - mean).powi(2)).sum::<f64>() / count).sqrt()
}

fn peaks(network: &Network, job: &Job) -> Answer {
    let Some(peaks) = osm::peaks(SUMMIT, PEAKS_RADIUS_M, network, job)? else {
        return Ok(Err("no answer".into()));
    };
    let elevation = peaks
        .iter()
        .find(|peak| {
            peak.tag("name")
                .is_some_and(|name| name.contains("Kasprowy Wierch"))
        })
        .and_then(Feature::elevation_m);
    Ok(match elevation {
        Some(elevation) if (1950.0..2020.0).contains(&elevation) => Ok(format!(
            "{} peaks, Kasprowy Wierch {elevation:.0} m",
            peaks.len()
        )),
        _ => Err(format!(
            "{} peaks, but Kasprowy Wierch at {elevation:?} m",
            peaks.len()
        )),
    })
}

// The town at the foot of the summit must be there.
fn settlements(network: &Network, job: &Job) -> Answer {
    let Some(places) = osm::settlements(SUMMIT, PLACES_RADIUS_M, network, job)? else {
        return Ok(Err("no answer".into()));
    };
    let town = places
        .iter()
        .find(|place| place.tag("name") == Some("Zakopane"))
        .and_then(|town| town.tag("place"));
    Ok(match town {
        Some(class) => Ok(format!("{} places, Zakopane is a {class}", places.len())),
        None => Err(format!("{} places, but no Zakopane", places.len())),
    })
}

fn map_features(network: &Network, job: &Job) -> Answer {
    let projection = Projection::of_track(&[SUMMIT.0, HUT.0]);
    let route = [SUMMIT, HUT].map(|(latitude, longitude)| projection.point(latitude, longitude));
    let size = FrameSize {
        width: 1920,
        height: 1080,
    };
    let features = osm::features(&View::of_route(&route, projection, size), network, job)?;
    let roads = features.iter().filter(|way| way.tag("highway").is_some());
    let roads = roads.count();
    let hut = features
        .iter()
        .find(|place| place.tag("tourism") == Some("alpine_hut"))
        .and_then(|hut| hut.tag("name"));
    Ok(match hut {
        Some(hut) if roads > 0 => Ok(format!("{roads} roads, hut: {hut}")),
        _ => Err(format!(
            "{} features, {roads} roads, hut: {hut:?}",
            features.len()
        )),
    })
}

fn place_name(network: &Network, job: &Job) -> Answer {
    Ok(
        osm::place_name(SUMMIT, "pl", network, job)?.and_then(|names| match names {
            (Some(place), Some(region)) => Ok(format!("{place}, {region}")),
            names => Err(format!("an answer without names: {names:?}")),
        }),
    )
}
