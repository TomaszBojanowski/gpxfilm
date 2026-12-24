// SPDX-License-Identifier: GPL-3.0-or-later

// One tile: asked for, kept in the cache, and read as a picture.

use std::cell::Cell;
use std::fs;
use std::time::{Duration, Instant};

use image::imageops::{self, FilterType};

use crate::blur::mirrored;
use crate::map::sources::Source;
use crate::map::tile_grid::{TileAt, on_map};
use crate::net::{self, Refusal, Request};
use crate::projection::EARTH_RADIUS_M;
use crate::{Error, Job, Network};

// The size of the tiles of a tile server, and of those asked for from a
// WMS, which draws a picture of any size.
const TILE_PX: u32 = 256;
const WMS_TILE_PX: u32 = 512;
const TILE_TIMEOUT_S: u64 = 20;
// A tile that comes slowly may take longer when only silence ends the wait.
const SLOW_TILE_TIMEOUT_S: u64 = 120;
// After each download: tile servers, and the slower WMS servers.
const PAUSE_S: f64 = 0.1;
const WMS_PAUSE_S: f64 = 0.5;
const LONGEST_RETRY_AFTER_S: f64 = 30.0;

// Answers that mean the server has nothing there (400 and the text: a
// WMTS tile out of range), and those that asking again does not change.
const NO_DATA: [u16; 3] = [400, 404, 410];
const REFUSED: [u16; 2] = [401, 403];
const OUT_OF_RANGE: &[u8] = b"TileOutOfRange";

// A pixel of a tile with no picture in it: see-through, pure white or pure
// black. Only large even patches count, at least EVEN_PATCH_PX across:
// bright scree and snow stay a part of the photo.
const OPAQUE: u8 = 128;
const WHITE: u8 = 252;
const BLACK: u8 = 3;
const EVEN_SHARE: f64 = 0.01;
pub(super) const EVEN_PATCH_PX: usize = 33;

pub(in crate::map) struct Tile {
    pub(in crate::map) pixels: Vec<[u8; 3]>,
    pub(in crate::map) empty: Option<Vec<bool>>,
}

// What came of one try for a tile.
pub(in crate::map) enum Got {
    Tile(Tile),
    // The server has no data there.
    NoData,
    // The server has tiles of another size.
    OtherSize(u32),
    Failed(Failure),
}

// The server did not give the tile this time: no answer, an error, or
// something else than a picture.
pub(in crate::map) struct Failure {
    pub(in crate::map) wait_s: f64,
    pub(in crate::map) ask_again: bool,
    pub(in crate::map) silent: bool,
}

impl Failure {
    const LAST: Self = Self {
        wait_s: 0.0,
        ask_again: false,
        silent: false,
    };
}

// The size of the tiles a source is first asked for.
pub(in crate::map) fn tile_px(source: &Source) -> u32 {
    if source.is_wms() {
        WMS_TILE_PX
    } else {
        TILE_PX
    }
}

// One try for a tile, or the tile from the cache. With `patience`, how long
// servers may still keep the film waiting for nothing, a failure is the last
// one of its server: nobody asks that server again for some time.
pub(in crate::map) fn tile(
    source: &Source,
    zoom: u8,
    tile_px: u32,
    at: TileAt,
    network: &Network,
    job: &Job,
    patience: Option<&Cell<Duration>>,
) -> Result<Got, Error> {
    job.check()?;
    let (x, y) = on_map(zoom, at);
    let path = network.cache.join(format!(
        "tiles/{}/{}-{tile_px}/{}/{}",
        &net::hash(&source.url)[..10],
        zoom,
        at.0,
        at.1
    ));
    let kept = net::kept(&path, None);
    let fresh = kept.is_none();
    let asked_at = Instant::now();
    let failed = |failure| {
        let Some(patience) = patience else {
            return Got::Failed(failure);
        };
        net::remember_failure(&source.url, asked_at);
        patience.set(patience.get().saturating_sub(asked_at.elapsed()));
        Got::Failed(Failure::LAST)
    };
    let bytes = if let Some(bytes) = kept {
        bytes
    } else {
        if patience.is_some() && net::has_failed(&source.url) {
            return Ok(Got::Failed(Failure::LAST));
        }
        let request = Request {
            url: &tile_url(&source.url, zoom, x, y, tile_px),
            query: None,
            timeout_s: if patience.is_some() {
                SLOW_TILE_TIMEOUT_S
            } else {
                TILE_TIMEOUT_S
            },
            longest_silence: patience.map(Cell::get),
            tries: 1,
        };
        let answer = net::fetch(&request, job)?;
        let pause_s = if source.is_wms() {
            WMS_PAUSE_S
        } else {
            PAUSE_S
        };
        net::rest(pause_s, job)?;
        match answer {
            Ok(bytes) => bytes,
            Err(refusal) => {
                return Ok(match refused(&refusal) {
                    Got::Failed(failure) => failed(failure),
                    got => got,
                });
            }
        }
    };
    let Ok(picture) = image::load_from_memory(&bytes) else {
        if !fresh {
            // A damaged file of the cache: asked for again next time.
            // When it cannot be removed, the next film finds it again.
            let _ = fs::remove_file(&path);
        }
        return Ok(match not_a_picture(&bytes) {
            Got::Failed(failure) if fresh => failed(failure),
            got => got,
        });
    };
    if fresh {
        net::keep(&path, &bytes)?;
    }
    let mut picture = picture.into_rgba8();
    if picture.dimensions() != (tile_px, tile_px) {
        let width = picture.width();
        if [TILE_PX, WMS_TILE_PX].contains(&width) && width != tile_px {
            return Ok(Got::OtherSize(width));
        }
        picture = imageops::resize(&picture, tile_px, tile_px, FilterType::Triangle);
    }
    let pixels = || picture.pixels().map(|pixel| pixel.0);
    let empty: Vec<bool> = pixels()
        .map(|[red, green, blue, alpha]| {
            alpha < OPAQUE || red.min(green).min(blue) >= WHITE || red.max(green).max(blue) <= BLACK
        })
        .collect();
    let share = empty.iter().filter(|empty| **empty).count() as f64 / empty.len() as f64;
    Ok(Got::Tile(Tile {
        pixels: pixels()
            .map(|[red, green, blue, _]| [red, green, blue])
            .collect(),
        empty: (share > EVEN_SHARE).then(|| large_patches(&empty, tile_px as usize)),
    }))
}

fn refused(refusal: &Refusal) -> Got {
    match refusal {
        Refusal::Status { code, .. } if NO_DATA.contains(code) => Got::NoData,
        Refusal::Status {
            code,
            retry_after_s,
        } => Got::Failed(Failure {
            wait_s: retry_after_s.min(LONGEST_RETRY_AFTER_S),
            ask_again: !REFUSED.contains(code),
            silent: false,
        }),
        Refusal::NoAnswer { .. } => Got::Failed(Failure {
            wait_s: 0.0,
            ask_again: true,
            silent: true,
        }),
    }
}

// What an answer without a picture means.
fn not_a_picture(bytes: &[u8]) -> Got {
    let blank = bytes.iter().all(u8::is_ascii_whitespace);
    let start = &bytes[..bytes.len().min(4096)];
    let out_of_range = start
        .windows(OUT_OF_RANGE.len())
        .any(|text| text == OUT_OF_RANGE);
    if blank || out_of_range {
        Got::NoData
    } else {
        // A page or an error report instead of the picture, or one cut
        // short.
        Got::Failed(Failure {
            wait_s: 0.0,
            ask_again: true,
            silent: false,
        })
    }
}

// The empty pixels that lie in an empty square EVEN_PATCH_PX across.
fn large_patches(empty: &[bool], side: usize) -> Vec<bool> {
    let not = |pixels: Vec<bool>| pixels.into_iter().map(|pixel| !pixel).collect::<Vec<_>>();
    let near_a_picture = grown(&not(empty.to_vec()), side);
    grown(&not(near_a_picture), side)
}

// The pixels with a true one in the square EVEN_PATCH_PX across around them.
fn grown(pixels: &[bool], side: usize) -> Vec<bool> {
    let reach = (EVEN_PATCH_PX / 2) as isize;
    // Along each row, and the picture turned over, so that the rows of the
    // second time are the columns.
    let along_and_turned = |pixels: &[bool]| -> Vec<bool> {
        (0..pixels.len())
            .map(|at| {
                let (column, row) = (at / side, at % side);
                (-reach..=reach)
                    .any(|off| pixels[row * side + mirrored(column as isize + off, side)])
            })
            .collect()
    };
    along_and_turned(&along_and_turned(pixels))
}

// The address of one tile. A template has either {z}, {x} and {y} (also
// {-y}, counted from the south, and {s}, a server name of a to c) or, for
// a WMS, {bbox}, {width}, {height} and {proj}.
pub(super) fn tile_url(template: &str, zoom: u8, x: u32, y: u32, tile_px: u32) -> String {
    let across_world = 1_u32 << zoom;
    let half_world_m = std::f64::consts::PI * EARTH_RADIUS_M;
    let tile_m = 2.0 * half_world_m / f64::from(across_world);
    let (west, north) = (
        -half_world_m + f64::from(x) * tile_m,
        half_world_m - f64::from(y) * tile_m,
    );
    let filled = template
        .replace("{z}", &zoom.to_string())
        .replace("{zoom}", &zoom.to_string())
        .replace("{x}", &x.to_string())
        .replace("{-y}", &(across_world - 1 - y).to_string())
        .replace("{y}", &y.to_string())
        .replace("{s}", ["a", "b", "c"][(x + y) as usize % 3])
        .replace("{proj}", "EPSG:3857")
        .replace("{width}", &tile_px.to_string())
        .replace("{height}", &tile_px.to_string())
        .replace(
            "{bbox}",
            &format!(
                "{west:.3},{:.3},{:.3},{north:.3}",
                north - tile_m,
                west + tile_m
            ),
        );
    // {switch:…} names the servers to choose from.
    let Some((start, rest)) = filled.split_once("{switch:") else {
        return filled;
    };
    let Some((servers, end)) = rest.split_once('}') else {
        return filled;
    };
    let servers: Vec<&str> = servers.split(',').collect();
    format!("{start}{}{end}", servers[(x + y) as usize % servers.len()])
}
