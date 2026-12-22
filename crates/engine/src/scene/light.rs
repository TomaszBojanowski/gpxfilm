// SPDX-License-Identifier: GPL-3.0-or-later

use rayon::prelude::*;
use tiny_skia::{Pixmap, PremultipliedColorU8};

// Darkens an opaque frame: its colours times `light`, from 0 to 1.
pub(super) fn dimmed(frame: &mut Pixmap, light: f64) {
    if light >= 1.0 {
        return;
    }
    // The same for every pixel with the same value.
    let values: [u8; 256] = std::array::from_fn(|value| (value as f64 * light) as u8);
    frame.pixels_mut().par_iter_mut().for_each(|pixel| {
        *pixel =
            opaque([pixel.red(), pixel.green(), pixel.blue()].map(|value| values[value as usize]));
    });
}

// Takes an opaque frame towards another one by a share from 0 to 1.
pub(super) fn mixed_into(frame: &mut Pixmap, other: &Pixmap, share: f64) {
    frame
        .pixels_mut()
        .par_iter_mut()
        .zip(other.pixels())
        .for_each(|(pixel, other)| {
            *pixel = mixed(
                *pixel,
                [other.red(), other.green(), other.blue()],
                share as f32,
            )
        });
}

// An opaque pixel taken towards a colour by a share from 0 to 1.
pub(super) fn mixed(
    pixel: PremultipliedColorU8,
    [red, green, blue]: [u8; 3],
    share: f32,
) -> PremultipliedColorU8 {
    let mix =
        |from: u8, to: u8| (f32::from(from) * (1.0 - share) + f32::from(to) * share).round() as u8;
    opaque([
        mix(pixel.red(), red),
        mix(pixel.green(), green),
        mix(pixel.blue(), blue),
    ])
}

fn opaque([red, green, blue]: [u8; 3]) -> PremultipliedColorU8 {
    PremultipliedColorU8::from_rgba(red, green, blue, u8::MAX).expect("an opaque colour is valid")
}
