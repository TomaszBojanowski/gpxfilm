// SPDX-License-Identifier: GPL-3.0-or-later

// The places of a map without a picture, and their edges.

use super::tile::EVEN_PATCH_PX;
use crate::blur::blur;
use crate::map::Rgb;

// A pixel of a mosaic is red, green, blue, and 255 where it has no picture.
pub(super) const EMPTY: [u8; 4] = [0, 0, 0, u8::MAX];
// JPEG leaves the white or the black around a photo a little uneven next to
// the photo.
const NEARLY_WHITE: u8 = 235;
const NEARLY_BLACK: u8 = 20;

// Takes the holes of a mosaic to the very edge of the photo. Holes are found
// as large even squares, which leave steps of white along a slanting edge.
// Nearly white pixels go only this near to a hole: farther ones may be snow.
pub(super) fn widen(mosaic: &mut [[u8; 4]], width: usize) {
    let around = |at: usize| {
        let column = at % width;
        [
            (column > 0).then(|| at - 1),
            (column + 1 < width).then_some(at + 1),
            at.checked_sub(width),
            Some(at + width),
        ]
    };
    let is_empty = |pixel: &[u8; 4]| pixel[3] > 0;
    let mut edge: Vec<usize> = (0..mosaic.len())
        .filter(|&at| is_empty(&mosaic[at]))
        .filter(|&at| {
            let mut around = around(at).into_iter().flatten();
            around.any(|next| mosaic.get(next).is_some_and(|pixel| !is_empty(pixel)))
        })
        .collect();
    for _ in 0..EVEN_PATCH_PX {
        let mut reached = Vec::new();
        for next in edge.into_iter().flat_map(around).flatten() {
            let Some(pixel) = mosaic.get_mut(next).filter(|pixel| !is_empty(pixel)) else {
                continue;
            };
            let [red, green, blue, _] = *pixel;
            // The first pixel of the photo is mixed with the white, so it
            // goes too, but nothing behind it.
            *pixel = EMPTY;
            if red.min(green).min(blue) >= NEARLY_WHITE || red.max(green).max(blue) <= NEARLY_BLACK
            {
                reached.push(next);
            }
        }
        edge = reached;
    }
}

// Gives the holes of a frame a soft edge: how far each pixel lies in one, 0
// to 1. `empty` is the share of each pixel without a picture, and `picture`
// is black there. Under the soft edge the photo goes on in the colours it has
// near by, as black or white would show through.
pub(super) fn soft_edge(
    picture: &mut [Rgb],
    empty: &[f32],
    width: usize,
    edge_px: f64,
) -> Vec<f32> {
    let near = blur(empty, width, edge_px);
    let in_hole = |near: f32| (near * 1.6 - 0.3).clamp(0.0, 1.0);
    for of in 0..3 {
        let colour: Vec<f32> = picture.iter().map(|pixel| pixel[of]).collect();
        let colour = blur(&colour, width, edge_px);
        for (((pixel, colour), empty), near) in picture.iter_mut().zip(colour).zip(empty).zip(&near)
        {
            if *empty > 0.0 && in_hole(*near) < 1.0 {
                pixel[of] = (pixel[of] + empty * colour / (1.0 - near)).min(1.0);
            }
        }
    }
    near.into_iter().map(in_hole).collect()
}
