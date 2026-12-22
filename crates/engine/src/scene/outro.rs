// SPDX-License-Identifier: GPL-3.0-or-later

// The card at the end of the film: the map dimmed, with the route alone,
// and the numbers coming in row by row.

use rayon::prelude::*;
use tiny_skia::{Mask, Pixmap, Rect, Transform};

use super::colour::RouteColour;
use super::heading::Heading;
use super::light::{dimmed, mixed_into};
use super::pen::{Face, Pen};
use super::route::RouteLine;
use super::series::Series;
use crate::blur::blur;
use crate::sprite::{MUTED, Sprite, WHITE, paint};
use crate::texts::duration;
use crate::timeline::smooth;

const MAP_LIGHT: f64 = 0.46;
// The glow of the route.
const GLOW_BLUR: f64 = 7.0;
const GLOW_STRENGTH: f32 = 0.9;
const MOST_GLOW: f32 = 0.6;

// In design units.
const LEFT: f64 = 96.0;
const RULE_LEFT: f64 = 98.0;
const RULE_ABOVE: f64 = 26.0;
const RULE_WIDTH: f64 = 58.0;
const RULE_HEIGHT: f64 = 5.0;
const NUMBERS_GAP: f64 = 70.0;
const NUMBER_SIZE: f64 = 62.0;
const NUMBER_HEIGHT: f64 = 66.0;
const CAPTION_SIZE: f64 = 22.0;
const CAPTION_HEIGHT: f64 = 30.0;
const CAPTION_GAP: f64 = 30.0;
const ROW_HEIGHT: f64 = 78.0;
const ROWS_BOTTOM: f64 = 1004.0;
const ROW_RISE: f64 = 10.0;

// When the first row starts to come in, how long after it the next one,
// and how long each takes.
const FIRST_ROW_S: f64 = 0.45;
const NEXT_ROW_S: f64 = 0.16;
const ROW_S: f64 = 0.4;
// The film ends in black.
const FADE_OUT_S: f64 = 0.7;
// Less standing still than this is not worth a row of its own.
const WORTH_MOVING_S: f64 = 120.0;

pub(super) struct Outro {
    // The card before its numbers.
    back: Pixmap,
    rows: Vec<(Sprite, Sprite)>,
    rule: Sprite,
    top_px: f64,
    row_px: f64,
    captions_left_px: f64,
    // The captions stand on the line of the numbers.
    caption_drop_px: f64,
    scale: f64,
}

impl Outro {
    // `line` is the coloured line of the route over its part of the frame.
    pub(super) fn new(
        map: &Pixmap,
        (route, line): (&RouteLine, &Mask),
        colour: &RouteColour,
        (heading, credit): (&Heading, &str),
        series: &Series,
        pen: &Pen,
    ) -> Self {
        let k = pen.scale;
        let mut back = map.clone();
        dimmed(&mut back, MAP_LIGHT);
        glowing(&mut back, route, line, colour, k);
        route.lay_ends(&mut back);
        heading.lay(&mut back, k);
        super::edges::draw_credit(&mut back, credit, pen);

        let texts = pen.texts;
        let mut numbers = vec![
            (texts.kilometres(series.length_shown_m()), texts.distance),
            (texts.metres(series.total_ascent_m), texts.ascent),
        ];
        if let Some(times) = &series.times {
            let (total_s, stood_s) = (times.total_s(), times.stood_s());
            numbers.push((duration(total_s), texts.elapsed));
            if stood_s > WORTH_MOVING_S {
                numbers.push((duration(total_s - stood_s), texts.moving));
            }
        }
        numbers.push((texts.metres(series.highest_m), texts.highest_point));
        let rows: Vec<(Sprite, Sprite)> = numbers
            .into_iter()
            .map(|(number, caption)| {
                let number = pen.row(number, (Face::Display, NUMBER_SIZE), WHITE, NUMBER_HEIGHT);
                let caption = pen.row(
                    caption,
                    (Face::Regular, CAPTION_SIZE),
                    MUTED,
                    CAPTION_HEIGHT,
                );
                (pen.text_alone(&[number]), pen.text_alone(&[caption]))
            })
            .collect();
        let [red, green, blue] = colour.plain;
        let rule = Sprite::drawn(RULE_WIDTH * k, RULE_HEIGHT * k, |rule| {
            let (width, height) = ((RULE_WIDTH * k) as f32, (RULE_HEIGHT * k) as f32);
            if let Some(rect) = Rect::from_xywh(0.0, 0.0, width, height) {
                let colour = paint([red, green, blue, u8::MAX]);
                rule.fill_rect(rect, &colour, Transform::identity(), None);
            }
        });
        let baseline = |font: crate::text::SizedFont, height: f64| {
            let (above, below) = font.line_px();
            (height * k - above - below) / 2.0 + above
        };
        let top_px = (heading.bottom() + NUMBERS_GAP) * k;
        let widest = rows
            .iter()
            .map(|(number, _)| number.width_px)
            .fold(0.0, f64::max);
        Self {
            back,
            row_px: (ROW_HEIGHT * k).min((ROWS_BOTTOM * k - top_px) / rows.len() as f64),
            rows,
            rule,
            top_px,
            captions_left_px: LEFT * k + widest + CAPTION_GAP * k,
            caption_drop_px: baseline(pen.fonts.display.at(NUMBER_SIZE * k), NUMBER_HEIGHT)
                - baseline(pen.fonts.regular.at(CAPTION_SIZE * k), CAPTION_HEIGHT),
            scale: k,
        }
    }

    // The card over `frame`, the last one of the route. `arrived` is how
    // far the card has come in, `at_s` the time since it started and
    // `left_s` until the film ends.
    pub(super) fn lay(&self, frame: &mut Pixmap, arrived: f64, at_s: f64, left_s: f64) {
        let k = self.scale;
        mixed_into(frame, &self.back, arrived);
        for (row, (number, caption)) in self.rows.iter().enumerate() {
            let since_s = at_s - FIRST_ROW_S - NEXT_ROW_S * row as f64;
            let visible = smooth((since_s / ROW_S).clamp(0.0, 1.0));
            let top = self.top_px + row as f64 * self.row_px + (1.0 - visible) * ROW_RISE * k;
            if row == 0 {
                let above = self.top_px - RULE_ABOVE * k;
                self.rule.lay(frame, (RULE_LEFT * k, above), visible);
            }
            number.lay(frame, (LEFT * k, top), visible);
            let at = (self.captions_left_px, top + self.caption_drop_px);
            caption.lay(frame, at, visible);
        }
        dimmed(frame, (left_s / FADE_OUT_S).min(1.0));
    }
}

// The route in its colours, without its casing, on a glow of its own.
fn glowing(back: &mut Pixmap, route: &RouteLine, line: &Mask, colour: &RouteColour, scale: f64) {
    let cover: Vec<f32> = line
        .data()
        .iter()
        .map(|on| f32::from(*on) / 255.0)
        .collect();
    let glow = blur(&cover, line.width() as usize, GLOW_BLUR * scale);
    let shares: Vec<f32> = cover
        .par_iter()
        .zip(&glow)
        .map(|(cover, glow)| {
            let glow = (glow * GLOW_STRENGTH).min(MOST_GLOW);
            cover + glow * (1.0 - cover)
        })
        .collect();
    route.colour(back, &shares, colour);
}
