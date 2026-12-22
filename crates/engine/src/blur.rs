// SPDX-License-Identifier: GPL-3.0-or-later

use rayon::prelude::*;

// The weights reach this many standard deviations from the middle.
const REACH: f64 = 4.0;

// A picture of one value a pixel, `width` pixels across, under a Gaussian
// blur. Beyond its edges the picture repeats as in a mirror.
pub(crate) fn blur(values: &[f32], width: usize, deviation_px: f64) -> Vec<f32> {
    let reach = (REACH * deviation_px + 0.5) as usize;
    let weights = weights(deviation_px, reach);
    let height = values.len() / width;
    // Each line is added up whole for one weight after another: loops the
    // compiler turns into vector instructions.
    let mut down = vec![0.0; values.len()];
    down.par_chunks_exact_mut(width)
        .enumerate()
        .for_each(|(y, out)| {
            for (at, weight) in weights.iter().enumerate() {
                let row = mirrored(y as isize + at as isize - reach as isize, height);
                let line = &values[row * width..][..width];
                for (out, value) in out.iter_mut().zip(line) {
                    *out += weight * value;
                }
            }
        });
    let mut across = vec![0.0; values.len()];
    across
        .par_chunks_exact_mut(width)
        .zip(down.par_chunks_exact(width))
        .for_each(|(out, line)| {
            let wide: Vec<f32> = (0..width + 2 * reach)
                .map(|x| line[mirrored(x as isize - reach as isize, width)])
                .collect();
            for (at, weight) in weights.iter().enumerate() {
                for (out, value) in out.iter_mut().zip(&wide[at..]) {
                    *out += weight * value;
                }
            }
        });
    across
}

fn weights(deviation_px: f64, reach: usize) -> Vec<f32> {
    let bell: Vec<f64> = (0..=2 * reach)
        .map(|at| {
            let off = (at as f64 - reach as f64) / deviation_px;
            (-0.5 * off * off).exp()
        })
        .collect();
    let sum: f64 = bell.iter().sum();
    bell.iter().map(|weight| (weight / sum) as f32).collect()
}

// The place in a line of `count` values that a place beyond its ends
// mirrors; the value at the edge comes twice.
pub(crate) fn mirrored(at: isize, count: usize) -> usize {
    let there_and_back = at.rem_euclid(2 * count as isize) as usize;
    there_and_back.min(2 * count - 1 - there_and_back)
}
