// SPDX-License-Identifier: GPL-3.0-or-later

// The photos as they are shown: each in a white border with a shadow, the
// time and the distance below it.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage};
use rayon::prelude::*;
use tiny_skia::{Pixmap, PremultipliedColorU8, Rect, Transform};

use super::pen::{Face, Pen};
use super::series::Series;
use crate::blur::blur;
use crate::photos::Photo;
use crate::sprite::{Sprite, WHITE, paint};

// The largest photo, as shares of the frame, and the height of its middle.
const WIDTH_SHARE: f64 = 0.66;
const HEIGHT_SHARE: f64 = 0.74;
const MIDDLE_SHARE: f64 = 0.47;
// In design units.
const BORDER: f64 = 7.0;
const SHADOW_ROOM: f64 = 40.0;
const SHADOW_DROP: f64 = 8.0;
const SHADOW_BLUR: f64 = 14.0;
const CAPTION_GAP: f64 = 12.0;
const SHADOW_OPACITY: f32 = 170.0 / 255.0;
// In place of a photo that cannot be opened.
const UNREADABLE: Rgb<u8> = Rgb([40, 40, 40]);

// A photo of a 4K film takes some 20 MB. The frames drawn at one time show
// no more than a few of them.
const MOST_KEPT: usize = 4;

pub(super) struct Card {
    picture: Sprite,
    caption: Sprite,
    top_px: f64,
    caption_top_px: f64,
}

// The group of a photo and its number there.
type Key = (usize, usize);

// The cards opened last, each with its group and its number there. A photo
// takes long to open, and is shown in many frames.
pub(super) struct Cards(Mutex<Vec<(Key, Arc<Card>)>>);

impl Cards {
    pub(super) fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    pub(super) fn get(&self, key: Key, open: impl FnOnce() -> Card) -> Arc<Card> {
        // A card is put there whole or not at all.
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, card)) = kept.iter().find(|(known, _)| *known == key) {
            return Arc::clone(card);
        }
        let card = Arc::new(open());
        if kept.len() == MOST_KEPT {
            kept.remove(0);
        }
        kept.push((key, Arc::clone(&card)));
        card
    }
}

impl Card {
    pub(super) fn open(
        photo: &Photo,
        series: &Series,
        (width, height): (u32, u32),
        pen: &Pen,
    ) -> Self {
        let k = pen.scale;
        let (width, height) = (f64::from(width), f64::from(height));
        let picture = read(&photo.path)
            .unwrap_or_else(|| DynamicImage::ImageRgb8(RgbImage::from_pixel(16, 9, UNREADABLE)));
        let (across, down) = (f64::from(picture.width()), f64::from(picture.height()));
        let fit = (WIDTH_SHARE * width / across).min(HEIGHT_SHARE * height / down);
        let side = |length: f64| ((length * fit) as u32).max(1);
        let picture = picture
            .resize_exact(side(across), side(down), FilterType::Lanczos3)
            .into_rgb8();
        let picture = framed(&picture, k);

        let mut caption = pen.texts.kilometres(series.shown_at(photo.along_m));
        if let Some(times) = &series.times {
            let taken_s = photo
                .taken_s
                .unwrap_or_else(|| series.time_at(photo.along_m));
            let time = pen.clock.time(times.start_s + taken_s);
            caption = format!("{time}     {caption}");
        }
        let top_px = MIDDLE_SHARE * height - picture.height_px / 2.0;
        Self {
            caption_top_px: top_px + picture.height_px + (CAPTION_GAP - SHADOW_ROOM) * k,
            caption: pen.text(&[pen.row(caption, (Face::Regular, 24.0), WHITE, 30.0)]),
            picture,
            top_px,
        }
    }

    pub(super) fn lay(&self, frame: &mut Pixmap, visible: f64) {
        let middle = f64::from(frame.width()) / 2.0;
        let left = |sprite: &Sprite| middle - sprite.width_px / 2.0;
        let (picture, caption) = (&self.picture, &self.caption);
        picture.lay(frame, (left(picture), self.top_px), visible);
        caption.lay(frame, (left(caption), self.caption_top_px), visible);
    }
}

// The photo the way up it was taken.
fn read(path: &Path) -> Option<DynamicImage> {
    let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(orientation);
    Some(picture)
}

fn framed(picture: &RgbImage, scale: f64) -> Sprite {
    let (border, room) = (
        (BORDER * scale).floor() as u32,
        (SHADOW_ROOM * scale).floor() as u32,
    );
    let (inner_width, inner_height) = (picture.width() + 2 * border, picture.height() + 2 * border);
    let (width, height) = (inner_width + 2 * room, inner_height + 2 * room);
    let drop = (SHADOW_DROP * scale).floor() as u32;
    let shadow: Vec<f32> = (0..width * height)
        .map(|at| {
            let (x, y) = (at % width, at / width);
            let across = x >= room && x < room + inner_width;
            let down = y >= room + drop && y < room + drop + inner_height;
            if across && down { SHADOW_OPACITY } else { 0.0 }
        })
        .collect();
    let shadow = blur(&shadow, width as usize, SHADOW_BLUR * scale);
    Sprite::drawn(f64::from(width), f64::from(height), |card| {
        card.pixels_mut()
            .par_iter_mut()
            .zip(&shadow)
            .for_each(|(pixel, shadow)| {
                let alpha = (shadow * 255.0).round() as u8;
                *pixel = PremultipliedColorU8::from_rgba(0, 0, 0, alpha)
                    .expect("black is valid at any alpha");
            });
        let edge = room as f32;
        if let Some(white) = Rect::from_xywh(edge, edge, inner_width as f32, inner_height as f32) {
            card.fill_rect(white, &paint(WHITE), Transform::identity(), None);
        }
        let start = room + border;
        let pixels = card.pixels_mut();
        for (x, y, &Rgb([red, green, blue])) in picture.enumerate_pixels() {
            let at = (start + y) * width + start + x;
            pixels[at as usize] = PremultipliedColorU8::from_rgba(red, green, blue, u8::MAX)
                .expect("an opaque colour is valid");
        }
    })
}
