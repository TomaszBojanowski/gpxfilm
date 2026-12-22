// SPDX-License-Identifier: GPL-3.0-or-later

// The colour of the route: one colour, or one that shows how steep or how
// fast each place was.

use tiny_skia::{Pixmap, PremultipliedColorU8};

use super::pen::{Face, Pen};
use super::placer::Room;
use super::series::Series;
use crate::numbers::{interpolate, moving_average, percentile};
use crate::sprite::{MUTED, Sprite};
use crate::{ColorBy, Job, Notice};

type Rgb = [u8; 3];

// Colours from the lowest value through the middle to the highest.
const SLOPE: [Rgb; 3] = [[42, 157, 143], [244, 211, 94], [229, 32, 46]];
const SPEED: [Rgb; 3] = [[69, 117, 180], [254, 224, 144], [215, 48, 39]];
const HEART_RATE: [Rgb; 3] = [[76, 175, 80], [255, 193, 7], [229, 32, 46]];
const ELEVATION: [Rgb; 3] = [[42, 157, 143], [244, 211, 94], [250, 248, 244]];
// Where there was no reading: gray, not a colour of the scale.
const NO_READING: Rgb = [170, 170, 170];

// Slopes are shown from this far down to this far up, in percent; of
// other values all but the lowest and the highest few.
const STEEPEST_PERCENT: f64 = 25.0;
const SCALE_PERCENTILES: [f64; 2] = [5.0, 95.0];
// The slope is averaged over this many places along the route.
const SLOPE_WINDOW: usize = 9;

// The legend, in design units.
const LEGEND_LEFT: f64 = 1656.0;
const LEGEND_RIGHT: f64 = 1856.0;
const LEGEND_NAME_TOP: f64 = 890.0;
const LEGEND_BAR_TOP: f64 = 914.0;
const LEGEND_BAR_HEIGHT: f64 = 10.0;
const LEGEND_NUMBERS_TOP: f64 = 927.0;
// The room it takes: left, top, right, bottom.
const LEGEND_BOX: [f64; 4] = [1646.0, 884.0, 1860.0, 950.0];

pub(super) struct RouteColour {
    // The colour of the film: of the whole route, when it shows nothing.
    pub(super) plain: Rgb,
    scale: Option<Scale>,
}

struct Scale {
    ramp: [Rgb; 3],
    // For evenly spaced places along the route, from 0 to 1; NaN where
    // there was no reading.
    tones: Vec<f64>,
    places: Vec<f64>,
    low: f64,
    high: f64,
    name: &'static str,
    unit: &'static str,
}

impl RouteColour {
    pub(super) fn new(
        plain: Rgb,
        by: Option<ColorBy>,
        series: &Series,
        pen: &Pen,
        job: &Job,
    ) -> Self {
        let scale = by.and_then(|by| {
            let scale = Scale::new(by, series, pen);
            if scale.is_none() {
                job.notice(Notice::NothingToColorBy);
            }
            scale
        });
        Self { plain, scale }
    }

    // The colour at a share of the route.
    pub(super) fn at(&self, share: f64) -> Rgb {
        self.scale.as_ref().map_or(self.plain, |scale| {
            scale.colour(interpolate(share, &scale.places, &scale.tones))
        })
    }

    // The room the legend takes from the labels.
    pub(super) fn legend_room(&self) -> Option<Room> {
        let [left, top, right, bottom] = LEGEND_BOX;
        let room = Room::new(left, top, right, bottom);
        self.scale.is_some().then_some(room)
    }

    pub(super) fn draw_legend(&self, base: &mut Pixmap, pen: &Pen) {
        let Some(scale) = &self.scale else {
            return;
        };
        let k = pen.scale;
        let width = ((LEGEND_RIGHT - LEGEND_LEFT) * k).floor();
        let bar = Sprite::drawn(width, (LEGEND_BAR_HEIGHT * k).floor(), |bar| {
            let columns = bar.width() as usize;
            for (at, pixel) in bar.pixels_mut().iter_mut().enumerate() {
                let tone = ((at % columns) as f64 + 0.5) / columns as f64;
                let [red, green, blue] = scale.colour(tone);
                *pixel = PremultipliedColorU8::from_rgba(red, green, blue, u8::MAX)
                    .expect("an opaque colour is valid");
            }
        });
        bar.lay(base, (LEGEND_LEFT * k, LEGEND_BAR_TOP * k), 1.0);
        let text = |text: String, face| pen.text(&[pen.row(text, (face, 16.0), MUTED, 20.0)]);
        let number = |value: f64| pen.texts.number(value, 0) + scale.unit;
        let name = text(scale.name.into(), Face::Semibold);
        name.lay(base, (LEGEND_LEFT * k, LEGEND_NAME_TOP * k), 1.0);
        let low = text(number(scale.low), Face::Regular);
        low.lay(base, (LEGEND_LEFT * k, LEGEND_NUMBERS_TOP * k), 1.0);
        let high = text(number(scale.high), Face::Regular);
        let right = LEGEND_RIGHT * k - high.width_px;
        high.lay(base, (right, LEGEND_NUMBERS_TOP * k), 1.0);
    }
}

impl Scale {
    // None when the track has nothing to show.
    fn new(by: ColorBy, series: &Series, pen: &Pen) -> Option<Self> {
        let texts = pen.texts;
        let (values, ramp, name, unit) = match by {
            ColorBy::Slope => (slope_percent(series), SLOPE, texts.slope, "%"),
            ColorBy::Speed => (
                series.speed_km_per_h.clone()?,
                SPEED,
                texts.speed,
                "\u{a0}km/h",
            ),
            ColorBy::HeartRate => (
                series.heart_rate_bpm.clone()?,
                HEART_RATE,
                texts.heart_rate,
                "",
            ),
            ColorBy::Elevation => (
                series.elevation_m.clone(),
                ELEVATION,
                texts.elevation,
                "\u{a0}m",
            ),
        };
        let known: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
        if known.is_empty() {
            return None;
        }
        let [low, high] = if by == ColorBy::Slope {
            [-STEEPEST_PERCENT, STEEPEST_PERCENT]
        } else {
            SCALE_PERCENTILES.map(|percent| percentile(&known, percent))
        };
        let length_m = series.length_m();
        Some(Self {
            ramp,
            tones: values
                .iter()
                .map(|value| ((value - low) / (high - low).max(1e-6)).clamp(0.0, 1.0))
                .collect(),
            places: series.at_m.iter().map(|at_m| at_m / length_m).collect(),
            low,
            high,
            name,
            unit,
        })
    }

    fn colour(&self, tone: f64) -> Rgb {
        if tone.is_nan() {
            return NO_READING;
        }
        let (from, to, part) = if tone < 0.5 {
            (self.ramp[0], self.ramp[1], tone * 2.0)
        } else {
            (self.ramp[1], self.ramp[2], tone * 2.0 - 1.0)
        };
        std::array::from_fn(|of| {
            let (from, to) = (f64::from(from[of]), f64::from(to[of]));
            (from + (to - from) * part).round() as u8
        })
    }
}

// The slope at each place along the route, in percent.
fn slope_percent(series: &Series) -> Vec<f64> {
    let (at_m, elevation_m) = (&series.at_m, &series.elevation_m);
    let last = at_m.len() - 1;
    let raw: Vec<f64> = (0..=last)
        .map(|at| {
            let (from, to) = (at.saturating_sub(1), (at + 1).min(last));
            100.0 * (elevation_m[to] - elevation_m[from]) / (at_m[to] - at_m[from])
        })
        .collect();
    moving_average(&raw, SLOPE_WINDOW)
}
