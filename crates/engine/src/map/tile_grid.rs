// SPDX-License-Identifier: GPL-3.0-or-later

use rayon::prelude::*;

use crate::projection::MapPoint;
use crate::view::View;

// The column and the row of a tile on an endless map.
pub(super) type TileAt = (i64, i64);

// The column and the row a tile has on the server: the world repeats to
// the east and to the west, and ends in the north and in the south.
pub(super) fn on_map(zoom: u8, (x, y): TileAt) -> (u32, u32) {
    let across_world = 1_i64 << zoom;
    (
        x.rem_euclid(across_world) as u32,
        y.clamp(0, across_world - 1) as u32,
    )
}

// The tiles of one zoom level that cover a frame. Levels are those of the
// usual web map: level z has 2^z tiles across the world.
#[derive(Debug, Clone, Copy)]
pub(super) struct TileGrid {
    pub(super) zoom: u8,
    pub(super) tile_px: u32,
    left: i64,
    top: i64,
    pub(super) across: usize,
    pub(super) down: usize,
}

// For each pixel of a frame along one axis: the pixel of the mosaic
// before it, and how far it is on the way to the next one.
type Samples = Vec<(usize, f32)>;

impl TileGrid {
    // The level whose pixels are at most `stretch` times as large as those
    // of the frame, between `lowest` and `highest`.
    pub(super) fn fitting_zoom(
        view: &View,
        tile_px: u32,
        stretch: f64,
        lowest: u8,
        highest: u8,
    ) -> u8 {
        let world_px = view.projection.world_m() * view.pixels_per_m;
        (world_px / (f64::from(tile_px) * stretch))
            .log2()
            .ceil()
            .clamp(f64::from(lowest), f64::from(highest)) as u8
    }

    pub(super) fn covering(view: &View, zoom: u8, tile_px: u32) -> Self {
        let (north_west, south_east) = view.corners();
        let (left, top) = tile_at(view, north_west, zoom);
        let (right, bottom) = tile_at(view, south_east, zoom);
        Self {
            zoom,
            tile_px,
            left,
            top,
            across: (right - left + 1) as usize,
            down: (bottom - top + 1) as usize,
        }
    }

    pub(super) fn count(&self) -> usize {
        self.across * self.down
    }

    // Column by column from the west, each from the north.
    pub(super) fn tiles(&self) -> Vec<TileAt> {
        (0..self.across as i64)
            .flat_map(|x| (0..self.down as i64).map(move |y| (x, y)))
            .map(|(x, y)| (self.left + x, self.top + y))
            .collect()
    }

    // Those of them that the pixels of a frame with a share above 0 are read
    // from.
    pub(super) fn tiles_over(&self, view: &View, shares: &[f32]) -> Vec<TileAt> {
        let side = self.tile_px as usize;
        let (columns, rows) = self.samples(view);
        let mut read = vec![false; self.count()];
        for (line, (row, _)) in shares.chunks_exact(columns.len()).zip(rows) {
            for (_, (column, _)) in line.iter().zip(&columns).filter(|(share, _)| **share > 0.0) {
                for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    read[(column + x) / side * self.down + (row + y) / side] = true;
                }
            }
        }
        let tiles = self.tiles().into_iter().zip(read);
        tiles.filter(|(_, read)| *read).map(|(at, _)| at).collect()
    }

    pub(super) fn middle(&self) -> TileAt {
        (
            self.left + (self.across as i64 - 1) / 2,
            self.top + (self.down as i64 - 1) / 2,
        )
    }

    // Where a tile starts in the mosaic of all of them, in pixels.
    pub(super) fn place(&self, (x, y): TileAt) -> (usize, usize) {
        let side = self.tile_px as usize;
        (
            (x - self.left) as usize * side,
            (y - self.top) as usize * side,
        )
    }

    // A frame read from the mosaic between its pixels, `N` values a pixel;
    // `values` gives those of a pixel of the mosaic.
    pub(super) fn frame<T: Copy + Sync, const N: usize>(
        &self,
        view: &View,
        mosaic: &[T],
        values: fn(T) -> [f32; N],
    ) -> Vec<[f32; N]> {
        let side = self.tile_px as usize;
        let width = self.across * side;
        let (columns, rows) = self.samples(view);
        rows.par_iter()
            .flat_map_iter(|&(row, down)| {
                let (above, below) = (&mosaic[row * width..], &mosaic[(row + 1) * width..]);
                columns.iter().map(move |&(column, right)| {
                    let across = |line: &[T]| {
                        let (left, next) = (values(line[column]), values(line[column + 1]));
                        std::array::from_fn::<f32, N, _>(|of| {
                            left[of] * (1.0 - right) + next[of] * right
                        })
                    };
                    let (above, below) = (across(above), across(below));
                    std::array::from_fn(|of| above[of] * (1.0 - down) + below[of] * down)
                })
            })
            .collect()
    }

    fn samples(&self, view: &View) -> (Samples, Samples) {
        let world_px = f64::from(self.tile_px) * f64::from(1_u32 << self.zoom);
        let along = |pixel: f64, first_tile: i64, tiles: usize| {
            let at = pixel - first_tile as f64 * f64::from(self.tile_px) - 0.5;
            let last = tiles * self.tile_px as usize - 2;
            let before = at.floor().clamp(0.0, last as f64);
            (before as usize, (at - before) as f32)
        };
        let columns = (0..view.size.width)
            .map(|x| {
                let (across, _) = of_world(view, view.point(f64::from(x) + 0.5, 0.0));
                along(across * world_px, self.left, self.across)
            })
            .collect();
        let rows = (0..view.size.height)
            .map(|y| {
                let (_, down) = of_world(view, view.point(0.0, f64::from(y) + 0.5));
                along(down * world_px, self.top, self.down)
            })
            .collect();
        (columns, rows)
    }
}

// A point as a share of the map of the world, from its north-west corner.
fn of_world(view: &View, point: MapPoint) -> (f64, f64) {
    let world_m = view.projection.world_m();
    (point.east_m / world_m + 0.5, point.south_m / world_m + 0.5)
}

fn tile_at(view: &View, point: MapPoint, zoom: u8) -> TileAt {
    let across_world = f64::from(1_u32 << zoom);
    let (x, y) = of_world(view, point);
    (
        (x * across_world).floor() as i64,
        (y * across_world).floor() as i64,
    )
}
