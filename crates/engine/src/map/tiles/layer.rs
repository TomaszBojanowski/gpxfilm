// SPDX-License-Identifier: GPL-3.0-or-later

// The background from one source: the tiles that cover the frame, asked
// for until the server has given what it can.

use std::cell::Cell;
use std::time::Duration;

use super::hole::{EMPTY, soft_edge, widen};
use super::mean;
use super::tile::{Got, Tile, tile, tile_px};
use crate::map::Rgb;
use crate::map::sources::Source;
use crate::map::tile_grid::{TileAt, TileGrid};
use crate::net;
use crate::view::{View, pixels_per_design_unit};
use crate::{Error, Job, Network, SourceTrouble, Stage};

const LOWEST_ZOOM: u8 = 2;
// A pixel of a tile is spread over at most this many of the frame.
const STRETCH: f64 = 1.3;
// The most pixels of tiles for a frame; a larger one takes a coarser level.
const MOST_MOSAIC_PX: usize = 30_000_000;
// A tile the server failed to give is asked for this many times in all,
const TRIES: u32 = 3;
// after a pause twice as long each time.
const TRY_PAUSE_S: f64 = 2.0;
const WMS_TRY_PAUSE_S: f64 = 4.0;
// This many tries in a row without any answer, and the server is down.
const SILENT_TRIES: u32 = 5;
// This many tiles still missing get one more try after a long pause.
const LAST_CHANCE_TILES: usize = 2;
const LAST_CHANCE_PAUSE_S: f64 = 10.0;
// A source that leaves more of its tiles missing than this is dropped.
const MOST_MISSING: f64 = 0.08;
// A source that shows nothing over more of its tile in the middle of the
// frame than this does not cover the place.
const MOST_EMPTY_MIDDLE: f64 = 0.9;
const HOLE_EDGE: f64 = 3.0;

// Why a source gives no background: the server is down, or the work ended.
pub(super) enum Stop {
    Down(SourceTrouble),
    Ended(Error),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::Ended(error)
    }
}

// The background from one source.
pub(super) struct Layer {
    pub(super) picture: Vec<Rgb>,
    // How far each pixel lies in a place without a picture, 0 to 1.
    pub(super) hole: Option<Vec<f32>>,
    // The share of the frame without a picture.
    pub(super) empty_share: f64,
    pub(super) missing: usize,
    pub(super) tiles: usize,
}

// One source asked for the tiles of one frame.
pub(super) struct Asking<'a> {
    pub(super) source: &'a Source,
    pub(super) view: &'a View,
    pub(super) network: &'a Network,
    pub(super) job: &'a Job,
    // The holes of another source to fill, one share for each pixel of the
    // frame: only the tiles over them are asked for. None: the whole frame.
    pub(super) holes: Option<&'a [f32]>,
    // How long a server that may fail for good can keep the film waiting.
    pub(super) patience: Option<&'a Cell<Duration>>,
}

impl Asking<'_> {
    fn try_pause_s(&self) -> f64 {
        if self.source.is_wms() {
            WMS_TRY_PAUSE_S
        } else {
            TRY_PAUSE_S
        }
    }

    fn down(&self) -> Stop {
        Stop::Down(SourceTrouble::new(self.source, 0, 0))
    }

    fn grid(&self, tile_px: u32) -> TileGrid {
        let mut zoom = TileGrid::fitting_zoom(
            self.view,
            tile_px,
            STRETCH,
            LOWEST_ZOOM,
            self.source.max_zoom,
        );
        loop {
            let grid = TileGrid::covering(self.view, zoom, tile_px);
            let mosaic_px = grid.count() * (tile_px * tile_px) as usize;
            if mosaic_px <= MOST_MOSAIC_PX || zoom == LOWEST_ZOOM {
                return grid;
            }
            zoom -= 1;
        }
    }

    fn tiles(&self, grid: &TileGrid) -> Vec<TileAt> {
        self.holes
            .map_or_else(|| grid.tiles(), |holes| grid.tiles_over(self.view, holes))
    }

    // The background from this source, or None when a `probe` finds that
    // it does not cover the middle of the frame.
    pub(super) fn layer(&self, probe: bool) -> Result<Option<Layer>, Stop> {
        let mut grid = self.grid(tile_px(self.source));
        let mut middle = self.middle(&grid)?;
        if let Got::OtherSize(tile_px) = middle {
            // Tiles of twice the density: the same data, one level lower.
            grid = self.grid(tile_px);
            middle = self.middle(&grid)?;
        }
        let covered = match &middle {
            Got::Tile(Tile {
                empty: Some(empty), ..
            }) => {
                let pixels = empty.iter().filter(|empty| **empty).count();
                pixels as f64 <= MOST_EMPTY_MIDDLE * empty.len() as f64
            }
            Got::Tile(_) => true,
            Got::NoData | Got::OtherSize(_) | Got::Failed(_) => false,
        };
        if probe && !covered {
            return Ok(None);
        }
        let mut tiles = Round {
            asking: self,
            grid,
            asked: self.tiles(&grid),
            got: Vec::new(),
            missing: 0,
            silent: 0,
        };
        let missing = tiles.all()?;
        Ok(Some(self.drawn(&tiles, missing)))
    }

    // The tile in the middle of the frame, or of those over the holes, with
    // all its tries.
    fn middle(&self, grid: &TileGrid) -> Result<Got, Stop> {
        let at = if self.holes.is_some() {
            let tiles = self.tiles(grid);
            tiles[tiles.len() / 2]
        } else {
            grid.middle()
        };
        let mut pause_s = self.try_pause_s();
        for tried in 1..=TRIES {
            let failure = match self.tile(grid, at)? {
                Got::Failed(failure) => failure,
                got => return Ok(got),
            };
            if !failure.ask_again {
                break;
            }
            if tried < TRIES {
                net::rest(failure.wait_s.max(pause_s), self.job)?;
                pause_s *= 2.0;
            } else {
                // The next source may live on the same server.
                net::rest(failure.wait_s, self.job)?;
            }
        }
        Err(self.down())
    }

    fn tile(&self, grid: &TileGrid, at: TileAt) -> Result<Got, Error> {
        tile(
            self.source,
            grid.zoom,
            grid.tile_px,
            at,
            self.network,
            self.job,
            self.patience,
        )
    }

    // The tiles put together and read at the pixels of the frame.
    fn drawn(&self, tiles: &Round, missing: usize) -> Layer {
        let grid = &tiles.grid;
        let side = grid.tile_px as usize;
        let width = grid.across * side;
        let mut mosaic = vec![EMPTY; width * grid.down * side];
        for (at, got) in &tiles.got {
            let Got::Tile(tile) = got else { continue };
            let (left, top) = grid.place(*at);
            for (of, &[red, green, blue]) in tile.pixels.iter().enumerate() {
                if tile.empty.as_ref().is_some_and(|empty| empty[of]) {
                    continue;
                }
                mosaic[(top + of / side) * width + left + of % side] = [red, green, blue, 0];
            }
        }
        // A tile not asked for has nothing to fill, so it is no hole.
        for at in grid.tiles() {
            if !tiles.asked.contains(&at) {
                let (left, top) = grid.place(at);
                for row in top..top + side {
                    mosaic[row * width + left..][..side].fill([0; 4]);
                }
            }
        }
        widen(&mut mosaic, width);
        let frame = grid.frame(self.view, &mosaic, |pixel: [u8; 4]| {
            pixel.map(|value| f32::from(value) / 255.0)
        });
        let mut picture: Vec<Rgb> = frame
            .iter()
            .map(|&[red, green, blue, _]| [red, green, blue])
            .collect();
        let empty: Vec<f32> = frame.iter().map(|pixel| pixel[3]).collect();
        let has_holes = mosaic.iter().any(|pixel| pixel[3] > 0);
        let hole = has_holes.then(|| {
            let edge_px = HOLE_EDGE * pixels_per_design_unit(self.view.size);
            soft_edge(&mut picture, &empty, self.view.size.width as usize, edge_px)
        });
        Layer {
            picture,
            hole,
            empty_share: mean(&empty),
            missing,
            tiles: tiles.asked.len(),
        }
    }
}

// The tiles of a frame, asked for in rounds: those that failed and are
// worth asking for again go into the next one.
struct Round<'a> {
    asking: &'a Asking<'a>,
    grid: TileGrid,
    asked: Vec<TileAt>,
    got: Vec<(TileAt, Got)>,
    // Tiles that asking again will not bring.
    missing: usize,
    // Tries in a row without any answer, over all rounds.
    silent: u32,
}

impl Round<'_> {
    // Asks for every tile; gives how many are missing in the end.
    fn all(&mut self) -> Result<usize, Stop> {
        let mut left = self.asked.clone();
        let mut pause_s = self.asking.try_pause_s();
        for tried in 1..=TRIES {
            left = self.ask(left)?;
            if left.is_empty() {
                break;
            }
            if tried < TRIES {
                net::rest(pause_s, self.asking.job)?;
                pause_s *= 2.0;
            }
        }
        if (1..=LAST_CHANCE_TILES).contains(&left.len()) {
            net::rest(LAST_CHANCE_PAUSE_S, self.asking.job)?;
            left = self.ask(left)?;
        }
        let missing = self.missing + left.len();
        let tiles = self.asked.len();
        if missing as f64 > MOST_MISSING * tiles as f64 {
            return Err(Stop::Down(SourceTrouble::new(
                self.asking.source,
                missing,
                tiles,
            )));
        }
        Ok(missing)
    }

    // One try for each tile; gives those to ask for again.
    fn ask(&mut self, tiles: Vec<TileAt>) -> Result<Vec<TileAt>, Stop> {
        let Asking { job, .. } = self.asking;
        let mut again = Vec::new();
        for at in tiles {
            let done = self.got.len() + self.missing;
            job.progress(Stage::MapTiles, done as u32, self.asked.len() as u32);
            let failure = match self.asking.tile(&self.grid, at)? {
                Got::Failed(failure) => failure,
                got => {
                    self.got.push((at, got));
                    self.silent = 0;
                    continue;
                }
            };
            if failure.ask_again {
                again.push(at);
            } else {
                self.missing += 1;
            }
            self.silent = if failure.silent { self.silent + 1 } else { 0 };
            if self.silent >= SILENT_TRIES {
                return Err(self.asking.down());
            }
            // The server said when to ask again: nothing goes out before.
            net::rest(failure.wait_s, job)?;
        }
        Ok(again)
    }
}
