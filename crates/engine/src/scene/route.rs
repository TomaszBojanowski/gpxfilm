// SPDX-License-Identifier: GPL-3.0-or-later

// The route in the frame: where each share of it lies, and its line.

use rayon::prelude::*;
use tiny_skia::{FillRule, Mask, Pixmap, Transform};

use super::colour::RouteColour;
use super::light::mixed;
use super::piece::Piece;
use crate::Track;
use crate::numbers::{interpolate, running_sum};
use crate::sprite::{DARK, WHITE, disc, line_path, round_stroke, stroke};
use crate::view::{View, pixels_per_design_unit};

// In design units: the points of the line lie this far apart;
const STEP: f64 = 1.25;
// the white casing and the coloured line on it;
const CASING_WIDTH: f64 = 12.0;
const LINE_WIDTH: f64 = 7.0;
// the dots of the way ahead;
const AHEAD_STEP: f64 = 9.0;
const AHEAD_RADIUS: f64 = 1.7;
const AHEAD_OPACITY: f64 = 0.8;
// a pixel of the line is reached when the route comes this near;
const REACH: f64 = 8.0;
// room around the line for its width;
const MARGIN: f64 = 22.0;
// the marks at its ends, and the one that moves along.
const END_RADIUS: f64 = 14.0;
const END_OUTLINE: f64 = 4.0;
const HEAD_RADIUS: f64 = 13.5;
const HEAD_MIDDLE: f64 = 8.5;

pub(super) struct Route {
    // Points a small step apart, in pixels, and the share of the route at
    // each of them.
    points_px: Vec<(f64, f64)>,
    shares: Vec<f64>,
    // The same for the vertices of the line of the track.
    pub(super) vertices_px: Vec<(f64, f64)>,
    pub(super) vertex_shares: Vec<f64>,
}

impl Route {
    pub(super) fn new(track: &Track, view: &View) -> Self {
        let vertices_px: Vec<(f64, f64)> =
            track.line.iter().map(|&point| view.pixel(point)).collect();
        let along_px = length_to(&vertices_px);
        let length_px = along_px[along_px.len() - 1];
        let (across, down): (Vec<f64>, Vec<f64>) = vertices_px.iter().copied().unzip();
        let step_px = STEP * pixels_per_design_unit(view.size);
        let steps = (length_px / step_px).ceil() as usize;
        let mut points_px: Vec<(f64, f64)> = (0..steps)
            .map(|step| {
                let at = step as f64 * step_px;
                (
                    interpolate(at, &along_px, &across),
                    interpolate(at, &along_px, &down),
                )
            })
            .collect();
        points_px.extend(vertices_px.last());
        Self {
            shares: as_shares(length_to(&points_px)),
            points_px,
            vertex_shares: as_shares(along_px),
            vertices_px,
        }
    }

    // Where a share of the route lies in the frame.
    pub(super) fn at(&self, share: f64) -> (f64, f64) {
        let after = self
            .shares
            .partition_point(|known| *known <= share)
            .clamp(1, self.shares.len() - 1);
        let (from, to) = (self.points_px[after - 1], self.points_px[after]);
        let step = self.shares[after] - self.shares[after - 1];
        let part = ((share - self.shares[after - 1]) / step).clamp(0.0, 1.0);
        (
            from.0 + (to.0 - from.0) * part,
            from.1 + (to.1 - from.1) * part,
        )
    }

    // Points 4 steps apart in design units, for measuring how far a label
    // is from the line.
    pub(super) fn outline(&self, scale: f64) -> Vec<(f64, f64)> {
        self.points_px
            .iter()
            .step_by(4)
            .map(|(x, y)| (x / scale, y / scale))
            .collect()
    }
}

fn length_to(points: &[(f64, f64)]) -> Vec<f64> {
    running_sum(
        points
            .windows(2)
            .map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1)),
    )
}

fn as_shares(length_to: Vec<f64>) -> Vec<f64> {
    let all = length_to[length_to.len() - 1];
    length_to.into_iter().map(|length| length / all).collect()
}

// The line of the route over the part of the frame it lies in, and the
// share of the route at which each pixel of it is reached.
pub(super) struct RouteLine {
    drawn: Piece,
    reached: Vec<f32>,
    ends: Vec<End>,
    colour: [u8; 3],
    scale: f64,
}

struct End {
    at_px: (f64, f64),
    colour: [u8; 4],
}

impl RouteLine {
    // Draws the way ahead on `base`, and gives the line that covers it as
    // the film goes on, also without its casing.
    pub(super) fn draw(
        base: &mut Pixmap,
        route: &Route,
        colour: &RouteColour,
        is_loop: bool,
        scale: f64,
    ) -> (Self, Mask) {
        let mut drawn = Piece::around(base, &route.points_px, MARGIN * scale);
        let points_px: Vec<(f64, f64)> =
            route.points_px.iter().map(|&at| drawn.inside(at)).collect();
        draw_ahead(base, route, scale);
        let path =
            line_path(&points_px, false).expect("the route has a length, so the path has a line");
        stroke(&mut drawn.pixmap, &path, CASING_WIDTH * scale, WHITE);
        let mut line = Mask::new(drawn.pixmap.width(), drawn.pixmap.height())
            .expect("a piece of a frame has no zero side");
        if let Some(outline) = path.stroke(&round_stroke(LINE_WIDTH * scale), 1.0) {
            line.fill_path(&outline, FillRule::Winding, true, Transform::identity());
        }
        let reached = reached(&drawn, &points_px, &route.shares, REACH * scale);
        drawn
            .pixmap
            .pixels_mut()
            .par_iter_mut()
            .zip(line.data())
            .zip(&reached)
            .filter(|((_, cover), _)| **cover > 0)
            .for_each(|((pixel, cover), reached)| {
                let colour = colour.at(f64::from(reached.min(1.0)));
                *pixel = mixed(*pixel, colour, f32::from(*cover) / 255.0);
            });
        let opaque = |[red, green, blue]: [u8; 3]| [red, green, blue, u8::MAX];
        let mut ends = vec![End {
            at_px: route.at(0.0),
            colour: opaque(colour.plain),
        }];
        if !is_loop {
            ends.push(End {
                at_px: route.at(1.0),
                colour: DARK,
            });
        }
        let drawn = Self {
            drawn,
            reached,
            ends,
            colour: colour.plain,
            scale,
        };
        (drawn, line)
    }

    // The line up to a share of the route, and the marks at its ends.
    pub(super) fn lay(&self, frame: &mut Pixmap, share: f64) {
        self.drawn
            .lay_where(frame, |at| f64::from(self.reached[at]) <= share);
        self.lay_ends(frame);
    }

    // Takes each pixel of a frame around the line towards the colour of the
    // line there, by its share in `shares`.
    pub(super) fn colour(&self, frame: &mut Pixmap, shares: &[f32], colour: &RouteColour) {
        self.drawn.change(frame, |at, pixel| {
            let colour = colour.at(f64::from(self.reached[at].min(1.0)));
            mixed(pixel, colour, shares[at])
        });
    }

    pub(super) fn lay_ends(&self, frame: &mut Pixmap) {
        for end in &self.ends {
            lay_end(frame, end.at_px, end.colour, self.scale);
        }
    }

    // The mark that moves along the line.
    pub(super) fn lay_head(&self, frame: &mut Pixmap, at_px: (f64, f64)) {
        let radii = (HEAD_RADIUS, HEAD_MIDDLE);
        lay_mark(frame, at_px, radii, self.colour, self.scale);
    }
}

// The mark of an end of the route.
pub(super) fn lay_end(frame: &mut Pixmap, (x, y): (f64, f64), colour: [u8; 4], scale: f64) {
    let at_px = (x.round_ties_even(), y.round_ties_even());
    let outline = Some((END_OUTLINE * scale, WHITE));
    disc(frame, at_px, END_RADIUS * scale, colour, outline);
}

// A coloured disc with a white middle, its radii in design units.
pub(super) fn lay_mark(
    frame: &mut Pixmap,
    at_px: (f64, f64),
    (radius, middle): (f64, f64),
    [red, green, blue]: [u8; 3],
    scale: f64,
) {
    disc(
        frame,
        at_px,
        radius * scale,
        [red, green, blue, u8::MAX],
        None,
    );
    disc(frame, at_px, middle * scale, WHITE, None);
}

fn draw_ahead(base: &mut Pixmap, route: &Route, scale: f64) {
    let length_px: f64 = length_to(&route.points_px).last().copied().unwrap_or(0.0);
    let step = AHEAD_STEP * scale / length_px;
    let colour = [255, 255, 255, (AHEAD_OPACITY * 255.0) as u8];
    let dots = (1.0 / step).ceil() as usize;
    for dot in 0..dots {
        disc(
            base,
            route.at(dot as f64 * step),
            AHEAD_RADIUS * scale,
            colour,
            None,
        );
    }
}

// The share of the route at which each pixel of a piece of the frame is
// reached; where the route comes by twice, the first time counts.
fn reached(piece: &Piece, points_px: &[(f64, f64)], shares: &[f64], reach_px: f64) -> Vec<f32> {
    let (width, height) = (
        piece.pixmap.width() as usize,
        piece.pixmap.height() as usize,
    );
    let mut reached = vec![f32::INFINITY; width * height];
    for (&(x, y), &share) in points_px.iter().zip(shares) {
        let span = |middle: f64, end: usize| {
            let from = (middle - reach_px).floor().max(0.0) as usize;
            from..((middle + reach_px).ceil().max(0.0) as usize + 1).min(end)
        };
        for row in span(y, height) {
            for column in span(x, width) {
                let off = (column as f64 + 0.5 - x).hypot(row as f64 + 0.5 - y);
                let first = &mut reached[row * width + column];
                if off <= reach_px && share < f64::from(*first) {
                    *first = share as f32;
                }
            }
        }
    }
    reached
}
