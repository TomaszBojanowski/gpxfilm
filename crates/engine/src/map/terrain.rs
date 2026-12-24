// SPDX-License-Identifier: GPL-3.0-or-later

// The terrain model: the elevation of the ground from tiles of Mapterhorn.

use std::collections::{BTreeSet, HashMap};

use image::ImageFormat;

use super::tile_grid::{TileGrid, on_map};
use crate::net::{self, Refusal, Request};
use crate::view::View;
use crate::{Error, Job, Network, Stage};

const TILE_PX: u32 = 512;
const LOWEST_ZOOM: u8 = 3;
const HIGHEST_ZOOM: u8 = 15;
// A pixel of the model is spread over at most this many of the frame.
const STRETCH: f64 = 1.6;
// A frame takes at most this many tiles; a larger one, a coarser level.
const MOST_TILES: usize = 90;
// After each download.
const PAUSE_S: f64 = 0.05;
const TILE_TIMEOUT_S: u64 = 60;
const TILE_TRIES: u32 = 3;
// The tiles for the elevation along a track: the same for every size of
// the film. They are no reason to wait long when there is no network.
const PROFILE_ZOOM: u8 = 12;
const PROFILE_TIMEOUT_S: u64 = 20;

// The elevation in metres at each pixel of a frame, row by row.
pub(super) fn elevation_m(view: &View, network: &Network, job: &Job) -> Result<Vec<f32>, Error> {
    let mut zoom = TileGrid::fitting_zoom(view, TILE_PX, STRETCH, LOWEST_ZOOM, HIGHEST_ZOOM);
    loop {
        let grid = TileGrid::covering(view, zoom, TILE_PX);
        if grid.count() <= MOST_TILES || zoom == LOWEST_ZOOM {
            match mosaic(&grid, network, job)? {
                Ok(mosaic) => {
                    let frame = grid.frame(view, &mosaic, |elevation| [elevation]);
                    return Ok(frame.into_iter().flatten().collect());
                }
                // No tiles at this level: the next coarser one.
                Err(Refusal::Status { .. }) if zoom > LOWEST_ZOOM => {}
                Err(refusal) => {
                    return Err(Error::TerrainModel {
                        reason: refusal.to_string(),
                    });
                }
            }
        }
        zoom -= 1;
    }
}

fn mosaic(
    grid: &TileGrid,
    network: &Network,
    job: &Job,
) -> Result<Result<Vec<f32>, Refusal>, Error> {
    let side = TILE_PX as usize;
    let width = grid.across * side;
    let mut mosaic = vec![0.0; width * grid.down * side];
    for (done, at) in grid.tiles().into_iter().enumerate() {
        job.progress(Stage::Terrain, done as u32, grid.count() as u32);
        let (x, y) = on_map(grid.zoom, at);
        let ask = Ask {
            timeout_s: TILE_TIMEOUT_S,
            tries: TILE_TRIES,
        };
        let tile = match tile(grid.zoom, x, y, &ask, network, job)? {
            Ok(tile) => tile,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let (left, top) = grid.place(at);
        for (row, line) in tile.chunks_exact(side).enumerate() {
            let start = (top + row) * width + left;
            mosaic[start..start + side].copy_from_slice(line);
        }
    }
    Ok(Ok(mosaic))
}

struct Ask {
    timeout_s: u64,
    tries: u32,
}

// The elevation in metres at each pixel of one tile.
fn tile(
    zoom: u8,
    x: u32,
    y: u32,
    ask: &Ask,
    network: &Network,
    job: &Job,
) -> Result<Result<Vec<f32>, Refusal>, Error> {
    job.check()?;
    let path = network.cache.join(format!("dem/{zoom}/{x}/{y}.webp"));
    if let Some(tile) = net::kept(&path, None).and_then(|bytes| elevations(&bytes)) {
        return Ok(Ok(tile));
    }
    let url = network
        .terrain
        .replace("{z}", &zoom.to_string())
        .replace("{x}", &x.to_string())
        .replace("{y}", &y.to_string());
    let request = Request {
        url: &url,
        query: None,
        timeout_s: ask.timeout_s,
        longest_silence: None,
        tries: ask.tries,
    };
    let bytes = match net::fetch(&request, job)? {
        Ok(bytes) => bytes,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some(tile) = elevations(&bytes) else {
        return Ok(Err(Refusal::NoAnswer {
            reason: "the server sent something else than a tile of the terrain model".into(),
        }));
    };
    net::keep(&path, &bytes)?;
    net::rest(PAUSE_S, job)?;
    Ok(Ok(tile))
}

// A tile has its elevations in the colours of a picture: red counts 256 m,
// green 1 m, blue 1/256 m, from -32768 m.
fn elevations(bytes: &[u8]) -> Option<Vec<f32>> {
    let picture = image::load_from_memory_with_format(bytes, ImageFormat::WebP)
        .ok()?
        .into_rgb8();
    (picture.dimensions() == (TILE_PX, TILE_PX)).then(|| {
        picture
            .pixels()
            .map(|pixel| {
                let [red, green, blue] = pixel.0.map(f32::from);
                red * 256.0 + green + blue / 256.0 - 32768.0
            })
            .collect()
    })
}

// The elevation in metres under each point of a track, read between the
// pixels of the model; None for a track over more than MOST_TILES tiles,
// several hundred kilometres long.
pub(crate) fn elevation_along_m(
    latitude_deg: &[f64],
    longitude_deg: &[f64],
    network: &Network,
    job: &Job,
) -> Result<Result<Option<Vec<f64>>, Refusal>, Error> {
    let side = i64::from(TILE_PX);
    let across_world = 1_i64 << PROFILE_ZOOM;
    let world_px = (across_world * side) as f64;
    // The place of each point in pixels of the whole map.
    let places: Vec<(f64, f64)> = latitude_deg
        .iter()
        .zip(longitude_deg)
        .map(|(latitude, longitude)| {
            let down = latitude.to_radians().tan().asinh() / std::f64::consts::PI;
            (
                (longitude + 180.0) / 360.0 * world_px - 0.5,
                (1.0 - down) / 2.0 * world_px - 0.5,
            )
        })
        .collect();
    let tile_of = |(x, y): (i64, i64)| {
        (
            x.div_euclid(side).rem_euclid(across_world),
            y.div_euclid(side).clamp(0, across_world - 1),
        )
    };
    // The four pixels of the model around each place, from the north-west.
    let around = |(x, y): (f64, f64)| {
        let (x, y) = (x.floor() as i64, y.floor() as i64);
        [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)]
    };
    let tiles_of = |corners: usize| -> BTreeSet<(i64, i64)> {
        places
            .iter()
            .flat_map(|&place| around(place).into_iter().take(corners))
            .map(tile_of)
            .collect()
    };
    if tiles_of(1).len() > MOST_TILES {
        return Ok(Ok(None));
    }
    let ask = Ask {
        timeout_s: PROFILE_TIMEOUT_S,
        tries: 1,
    };
    let mut tiles = HashMap::new();
    for (x, y) in tiles_of(4) {
        match tile(PROFILE_ZOOM, x as u32, y as u32, &ask, network, job)? {
            Ok(tile) => tiles.insert((x, y), tile),
            Err(refusal) => return Ok(Err(refusal)),
        };
    }
    let elevation_m = |(x, y): (i64, i64)| {
        let at = tile_of((x, y));
        let row = (y - at.1 * side).clamp(0, side - 1);
        f64::from(tiles[&at][(row * side + x.rem_euclid(side)) as usize])
    };
    let along = places
        .iter()
        .map(|&(x, y)| {
            let [north_west, north_east, south_west, south_east] = around((x, y)).map(elevation_m);
            let (right, down) = (x - x.floor(), y - y.floor());
            let north = north_west * (1.0 - right) + north_east * right;
            let south = south_west * (1.0 - right) + south_east * right;
            north * (1.0 - down) + south * down
        })
        .collect();
    Ok(Ok(Some(along)))
}
