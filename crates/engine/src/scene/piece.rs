// SPDX-License-Identifier: GPL-3.0-or-later

use rayon::prelude::*;
use tiny_skia::{Pixmap, PremultipliedColorU8};

// A rectangle of a frame, changed apart from it and laid back pixel by
// pixel.
pub(super) struct Piece {
    left: usize,
    top: usize,
    pub(super) pixmap: Pixmap,
}

const BYTES: usize = 4;

impl Piece {
    // The part of `frame` around the points, with a margin, as it is now.
    pub(super) fn around(frame: &Pixmap, points_px: &[(f64, f64)], margin_px: f64) -> Self {
        let margin = margin_px.floor() as i64;
        let span = |of: fn(&(f64, f64)) -> f64, end: u32| {
            let (low, high) = points_px
                .iter()
                .map(of)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
                    (low.min(v), high.max(v))
                });
            let from = (low as i64 - margin).clamp(0, i64::from(end) - 1) as usize;
            let to = (high as i64 + margin + 1).clamp(0, i64::from(end)) as usize;
            (from, to.max(from + 1))
        };
        let (left, right) = span(|point| point.0, frame.width());
        let (top, bottom) = span(|point| point.1, frame.height());
        let mut pixmap = Pixmap::new((right - left) as u32, (bottom - top) as u32)
            .expect("a piece of a frame has no zero side");
        let width = frame.width() as usize * BYTES;
        for (row, line) in pixmap
            .data_mut()
            .chunks_exact_mut((right - left) * BYTES)
            .enumerate()
        {
            let start = (top + row) * width + left * BYTES;
            line.copy_from_slice(&frame.data()[start..start + line.len()]);
        }
        Self { left, top, pixmap }
    }

    // A place of the frame, counted from the corner of the piece.
    pub(super) fn inside(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (x - self.left as f64, y - self.top as f64)
    }

    // Puts those pixels of the piece into the frame whose place in the
    // piece, row by row, `shown` takes.
    pub(super) fn lay_where(&self, frame: &mut Pixmap, shown: impl Fn(usize) -> bool + Sync) {
        let pixels = self.pixmap.pixels();
        self.change(
            frame,
            |at, pixel| if shown(at) { pixels[at] } else { pixel },
        );
    }

    // Changes the pixels of a frame that lie under the piece, each known by
    // its place in the piece.
    pub(super) fn change(
        &self,
        frame: &mut Pixmap,
        change: impl Fn(usize, PremultipliedColorU8) -> PremultipliedColorU8 + Sync,
    ) {
        let (width, piece_width) = (frame.width() as usize, self.pixmap.width() as usize);
        frame
            .pixels_mut()
            .par_chunks_exact_mut(width)
            .skip(self.top)
            .take(self.pixmap.height() as usize)
            .enumerate()
            .for_each(|(row, line)| {
                let line = &mut line[self.left..self.left + piece_width];
                for (column, pixel) in line.iter_mut().enumerate() {
                    *pixel = change(row * piece_width + column, *pixel);
                }
            });
    }
}
