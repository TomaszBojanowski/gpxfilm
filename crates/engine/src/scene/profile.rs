// SPDX-License-Identifier: GPL-3.0-or-later

// The elevation profile at the bottom left of the frame.

use tiny_skia::Pixmap;

use super::pen::{Face, Pen};
use super::piece::Piece;
use super::route::lay_mark;
use super::series::Series;
use crate::sprite::{DARK, MUTED, Sprite, WHITE, disc, line_path, polygon, stroke};

// In design units.
const LEFT: f64 = 96.0;
const TOP: f64 = 790.0;
const WIDTH: f64 = 560.0;
const HEIGHT: f64 = 140.0;
const MARGIN: f64 = 10.0;
const NUMBERS_TOP: f64 = TOP + HEIGHT + 10.0;
const LOWEST_TOP: f64 = TOP + HEIGHT + 9.0;
const HIGHEST_GAP: f64 = 34.0;
// The elevation of the lowest place is left out this near to the ends,
// where it would run into the numbers of the distance.
const LOWEST_FROM: f64 = 80.0;
const LOWEST_TO: f64 = WIDTH - 110.0;
// Room above and below the line: a share of its height, and at least this.
const ROOM_SHARE: f64 = 0.12;
const LEAST_ROOM_M: f64 = 8.0;

const AREA: [u8; 4] = [255, 255, 255, 36];
const LINE_AHEAD: [u8; 4] = [255, 255, 255, 115];
const LINE_AHEAD_WIDTH: f64 = 3.0;
const LINE_WIDTH: f64 = 4.0;
// The mark that moves along: its radius and that of its white middle.
const HEAD: (f64, f64) = (8.0, 4.5);
const PLACE_SIZE: f64 = 15.0;

pub(super) struct Profile {
    // The part of the frame with the whole line bright.
    bright: Piece,
    axes: Axes,
    place: Sprite,
    colour: [u8; 3],
}

// Where a share of the route and an elevation lie in the frame.
struct Axes {
    low_m: f64,
    range_m: f64,
    scale: f64,
}

impl Axes {
    fn at(&self, share: f64, elevation_m: f64) -> (f64, f64) {
        let up = (elevation_m - self.low_m) / self.range_m;
        (
            (LEFT + share * WIDTH) * self.scale,
            (TOP + HEIGHT - up * HEIGHT) * self.scale,
        )
    }
}

impl Profile {
    pub(super) fn draw(
        base: &mut Pixmap,
        series: &Series,
        distance_m: f64,
        colour: [u8; 3],
        pen: &Pen,
    ) -> Self {
        let k = pen.scale;
        let elevation_m = &series.elevation_m;
        let end_of = |better: fn(f64, f64) -> bool| {
            (0..elevation_m.len()).fold(0, |best, at| {
                if better(elevation_m[at], elevation_m[best]) {
                    at
                } else {
                    best
                }
            })
        };
        let (highest, lowest) = (end_of(|a, b| a > b), end_of(|a, b| a < b));
        let (low_m, high_m) = (elevation_m[lowest], elevation_m[highest]);
        let room_m = ((high_m - low_m) * ROOM_SHARE).max(LEAST_ROOM_M);
        let place = Sprite::drawn(PLACE_SIZE * k, PLACE_SIZE * k, |sprite| {
            let middle = PLACE_SIZE / 2.0 * k;
            let [red, green, blue] = colour;
            let outline = Some((2.0 * k, DARK));
            disc(
                sprite,
                (middle, middle),
                6.0 * k,
                [red, green, blue, u8::MAX],
                outline,
            );
        });
        let corners = [
            (LEFT * k, TOP * k),
            ((LEFT + WIDTH) * k, (TOP + HEIGHT) * k),
        ];
        let axes = Axes {
            low_m: low_m - room_m,
            range_m: high_m - low_m + 2.0 * room_m,
            scale: k,
        };
        let length_m = series.length_m();
        let line: Vec<(f64, f64)> = series
            .at_m
            .iter()
            .zip(elevation_m)
            .map(|(at_m, elevation_m)| axes.at(at_m / length_m, *elevation_m))
            .collect();
        let mut area = line.clone();
        area.extend([corners[1], (corners[0].0, corners[1].1)]);
        polygon(base, &area, AREA, None);
        let path = line_path(&line, false).expect("the profile is a line");
        stroke(base, &path, LINE_AHEAD_WIDTH * k, LINE_AHEAD);

        let text = |text: String, size: f64, height: f64| {
            pen.text(&[pen.row(text, (Face::Regular, size), MUTED, height)])
        };
        let start = text("0\u{a0}km".into(), 18.0, 22.0);
        start.lay(base, (LEFT * k, NUMBERS_TOP * k), 1.0);
        let end = text(pen.texts.kilometres(distance_m), 18.0, 22.0);
        let right = (LEFT + WIDTH) * k;
        end.lay(base, (right - end.width_px, NUMBERS_TOP * k), 1.0);
        let mut mark = |at: usize, size: f64, top_px: f64| {
            let number = text(pen.texts.metres(elevation_m[at]), size, 24.0);
            let left = (line[at].0 - number.width_px / 2.0)
                .clamp(LEFT * k, (right - number.width_px).max(LEFT * k));
            number.lay(base, (left, top_px), 1.0);
        };
        mark(highest, 20.0, line[highest].1 - HIGHEST_GAP * k);
        let lowest_at = line[lowest].0 / k - LEFT;
        if lowest_at > LOWEST_FROM && lowest_at < LOWEST_TO {
            mark(lowest, 18.0, LOWEST_TOP * k);
        }

        let mut bright = Piece::around(base, &corners, MARGIN * k);
        let inside: Vec<(f64, f64)> = line.iter().map(|&at| bright.inside(at)).collect();
        let path = line_path(&inside, false).expect("the profile is a line");
        stroke(&mut bright.pixmap, &path, LINE_WIDTH * k, WHITE);
        Self {
            bright,
            axes,
            place,
            colour,
        }
    }

    // The line up to a share of the route, and the mark at its end.
    // `places` are the shares at which labelled places lie, each with its
    // opacity.
    pub(super) fn lay(
        &self,
        frame: &mut Pixmap,
        share: f64,
        series: &Series,
        places: &[(f64, f64)],
    ) {
        let scale = self.axes.scale;
        let width = self.bright.pixmap.width() as usize;
        let drawn = (share * WIDTH * scale + MARGIN * scale).round() as usize;
        self.bright.lay_where(frame, |at| at % width < drawn);
        let on_line = |share: f64| {
            let elevation_m = series.elevation_at(share * series.length_m());
            self.axes.at(share, elevation_m)
        };
        for &(place, opacity) in places {
            let (x, y) = on_line(place);
            let (left, top) = (
                x - self.place.width_px / 2.0,
                y - self.place.height_px / 2.0,
            );
            self.place.lay(frame, (left, top), opacity);
        }
        lay_mark(frame, on_line(share), HEAD, self.colour, scale);
    }
}
