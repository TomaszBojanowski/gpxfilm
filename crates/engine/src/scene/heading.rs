// SPDX-License-Identifier: GPL-3.0-or-later

// The left of the frame: the title, the line under it and the counters.

use tiny_skia::Pixmap;

use super::pen::{Face, Pen};
use super::placer::Room;
use super::series::Series;
use crate::numbers::interpolate;
use crate::sprite::{MUTED, Sprite, WHITE};
use crate::texts::duration;
use crate::{Settings, Track};

// In design units.
const LEFT: f64 = 96.0;
const TITLE_TOP: f64 = 96.0;
// The sizes of the title, the largest one that fits; the last one is
// taken as it is.
const TITLE_SIZES: [f64; 6] = [112.0, 96.0, 84.0, 72.0, 60.0, 50.0];
const TITLE_LINE: f64 = 0.93;
const TITLE_WIDTH: f64 = 640.0;
const TITLE_WRAP_WIDTH: f64 = 600.0;
const TITLE_HEIGHT: f64 = 345.0;
// A title larger than this has at most three lines, a smaller one four.
const LARGE_TITLE: f64 = 72.0;
const SUBTITLE_GAP: f64 = 18.0;
const SUBTITLE_LEFT: f64 = 98.0;
const SUBTITLE_LINE: f64 = 34.0;
const ROOM_RIGHT: f64 = 50.0;
const ROOM_BELOW: f64 = 80.0;
const COUNTERS_GAP: f64 = 58.0;
const COUNTER_SIZE: f64 = 60.0;
const COUNTER_CAPTION_TOP: f64 = 62.0;
const COUNTER_APART: f64 = 40.0;
const LIVE_SIZE: f64 = 38.0;
const LIVE_TOP: f64 = 124.0;
const LIVE_CAPTION_TOP: f64 = 166.0;
const LIVE_APART: f64 = 34.0;

#[derive(Debug, Clone, Copy)]
enum Count {
    Distance,
    Ascent,
    Elapsed,
    Clock,
    Elevation,
    Speed,
    HeartRate,
}

// A number that changes as the route is drawn.
struct Counter {
    count: Count,
    left: f64,
    top: f64,
    size: f64,
}

pub(super) struct Counters(Vec<Counter>);

// The title and the line under it.
pub(super) struct Heading {
    title: Sprite,
    subtitle: Option<Sprite>,
    subtitle_top: f64,
}

impl Heading {
    // `place` is the name of the town and that of its region, when the film
    // takes its title from the map.
    pub(super) fn new(
        settings: &Settings,
        track: &Track,
        (town, region): (Option<&str>, Option<&str>),
        pen: &Pen,
    ) -> Self {
        let title = settings
            .title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .or(town)
            .unwrap_or_else(|| track.title());
        let (lines, size) = title_lines(title, pen);
        let line_height = size * TITLE_LINE;
        let rows: Vec<_> = lines
            .iter()
            .map(|line| pen.row(line, (Face::Display, size), WHITE, line_height))
            .collect();
        let subtitle = settings.subtitle.clone().or_else(|| {
            let (day, month, year) = pen.clock.date(track.times.as_ref()?.start_s);
            let month = pen.texts.months[month as usize - 1];
            let region = region.map_or_else(String::new, |region| format!("{region}, "));
            Some(format!("{region}{day} {month} {year}"))
        });
        let subtitle = subtitle.filter(|subtitle| !subtitle.is_empty());
        Self {
            title: pen.text(&rows),
            subtitle: subtitle.map(|subtitle| {
                pen.text(&[pen.row(subtitle, (Face::Regular, 28.0), MUTED, SUBTITLE_LINE)])
            }),
            subtitle_top: TITLE_TOP + line_height * lines.len() as f64 + SUBTITLE_GAP,
        }
    }

    pub(super) fn lay(&self, frame: &mut Pixmap, scale: f64) {
        self.title
            .lay(frame, (LEFT * scale, TITLE_TOP * scale), 1.0);
        if let Some(subtitle) = &self.subtitle {
            let at = (SUBTITLE_LEFT * scale, self.subtitle_top * scale);
            subtitle.lay(frame, at, 1.0);
        }
    }

    // The room it takes, in design units, with some around it.
    pub(super) fn room(&self, scale: f64) -> Room {
        let widths = [Some(&self.title), self.subtitle.as_ref()];
        let widest_px = widths
            .into_iter()
            .flatten()
            .map(|text| text.width_px)
            .fold(0.0, f64::max);
        let right = LEFT + widest_px / scale + ROOM_RIGHT;
        Room::new(0.0, 0.0, right, self.subtitle_top + ROOM_BELOW)
    }

    // Where it ends, in design units.
    pub(super) fn bottom(&self) -> f64 {
        self.subtitle_top
            + if self.subtitle.is_some() {
                SUBTITLE_LINE
            } else {
                0.0
            }
    }
}

// Draws the captions of the counters on `base`, under the heading.
pub(super) fn draw_captions(
    base: &mut Pixmap,
    settings: &Settings,
    series: &Series,
    heading: &Heading,
    pen: &Pen,
) -> Counters {
    let k = pen.scale;
    let top = heading.bottom() + COUNTERS_GAP;
    let timed = series.times.is_some();
    let mut main = vec![Count::Distance, Count::Ascent];
    main.extend(timed.then_some(Count::Elapsed));
    let mut counters = Vec::new();
    let mut left = LEFT;
    for count in main {
        // As wide as its last number, or as that number with wider digits.
        let last = text(count, 1.0, None, series, pen);
        let width =
            width(&last, COUNTER_SIZE, pen).max(width(&last.replace('1', "0"), COUNTER_SIZE, pen));
        let caption = caption(count, 20.0, 26.0, pen);
        caption.lay(base, (left * k, (top + COUNTER_CAPTION_TOP) * k), 1.0);
        counters.push(Counter {
            count,
            left,
            top,
            size: COUNTER_SIZE,
        });
        left += width.max(caption.width_px) / k + COUNTER_APART;
    }
    if settings.counters {
        let mut live = vec![(Count::Elevation, "8888\u{a0}m")];
        if timed {
            live.insert(0, (Count::Clock, "00:00"));
            live.push((Count::Speed, "88,8\u{a0}km/h"));
        }
        live.extend(
            series
                .heart_rate_bpm
                .is_some()
                .then_some((Count::HeartRate, "188")),
        );
        let mut left = LEFT;
        for (count, widest) in live {
            let caption = caption(count, 17.0, 22.0, pen);
            caption.lay(base, (left * k, (top + LIVE_CAPTION_TOP) * k), 1.0);
            counters.push(Counter {
                count,
                left,
                top: top + LIVE_TOP,
                size: LIVE_SIZE,
            });
            left += width(widest, LIVE_SIZE, pen).max(caption.width_px) / k + LIVE_APART;
        }
    }
    Counters(counters)
}

impl Counters {
    // The numbers at a share of the route. At a stop the clock shows
    // `clock_s`, the time since the start of the track.
    pub(super) fn lay(
        &self,
        frame: &mut Pixmap,
        share: f64,
        clock_s: Option<f64>,
        series: &Series,
        pen: &Pen,
    ) {
        let k = pen.scale;
        for counter in &self.0 {
            let text = text(counter.count, share, clock_s, series, pen);
            // The line of a large number is as high as its digits.
            let height = if counter.size < COUNTER_SIZE {
                40.0
            } else {
                60.0
            };
            let row = pen.row(text, (Face::Display, counter.size), WHITE, height);
            pen.text(&[row])
                .lay(frame, (counter.left * k, counter.top * k), 1.0);
        }
    }
}

fn width(text: &str, size: f64, pen: &Pen) -> f64 {
    pen.fonts.display.at(size * pen.scale).width_px(text)
}

fn caption(count: Count, size: f64, height: f64, pen: &Pen) -> Sprite {
    let texts = pen.texts;
    let caption = match count {
        Count::Distance => texts.distance,
        Count::Ascent => texts.ascent,
        Count::Elapsed => texts.elapsed,
        Count::Clock => texts.time,
        Count::Elevation => texts.elevation,
        Count::Speed => texts.speed,
        Count::HeartRate => texts.heart_rate,
    };
    pen.text(&[pen.row(caption, (Face::Regular, size), MUTED, height)])
}

// What a counter shows at a share of the route.
fn text(count: Count, share: f64, clock_s: Option<f64>, series: &Series, pen: &Pen) -> String {
    let at_m = share * series.length_m();
    let at = |values: &Option<Vec<f64>>| {
        let values = values.as_ref()?;
        Some(interpolate(at_m, &series.at_m, values)).filter(|v| v.is_finite())
    };
    let seconds = || match (clock_s, &series.times) {
        (Some(clock_s), _) => clock_s,
        (None, Some(times)) if share >= 1.0 => times.total_s(),
        _ => series.time_at(at_m),
    };
    match count {
        Count::Distance => pen.texts.kilometres(series.shown_at(at_m)),
        Count::Ascent if share >= 1.0 => pen.texts.metres(series.total_ascent_m),
        Count::Ascent => pen.texts.metres(series.ascent_at(at_m)),
        Count::Elapsed => duration(seconds()),
        Count::Clock => {
            let start_s = series.times.as_ref().map_or(0.0, |times| times.start_s);
            pen.clock.time(start_s + seconds())
        }
        Count::Elevation => pen.texts.metres(series.elevation_at(at_m)),
        Count::Speed => {
            let speed = at(&series.speed_km_per_h).unwrap_or(0.0);
            pen.texts.with_unit(speed, 1, "km/h")
        }
        // No reading in a longer gap.
        Count::HeartRate => at(&series.heart_rate_bpm)
            .map_or_else(|| "–".into(), |bpm| pen.texts.number(bpm.round(), 0)),
    }
}

// The lines of the title and their size. Line breaks of the user are kept
// when the lines fit at some size; otherwise the title is wrapped.
fn title_lines(title: &str, pen: &Pen) -> (Vec<String>, f64) {
    let given: Vec<String> = title
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    let widest = |lines: &[String], size: f64| {
        lines
            .iter()
            .map(|line| width(line, size, pen) / pen.scale)
            .fold(0.0, f64::max)
    };
    if given.len() > 1 {
        let fits = |size: &f64| {
            widest(&given, *size) <= TITLE_WIDTH
                && given.len() as f64 * size * TITLE_LINE <= TITLE_HEIGHT
        };
        if let Some(size) = TITLE_SIZES.into_iter().find(fits) {
            return (given, size);
        }
    }
    let words = given.join(" ");
    let wrapped = |size: f64| {
        let mut lines = vec![String::new()];
        for word in words.split_whitespace() {
            let line = lines.len() - 1;
            let longer = format!("{} {word}", lines[line]);
            if lines[line].is_empty() {
                word.clone_into(&mut lines[line]);
            } else if width(&longer, size, pen) > TITLE_WRAP_WIDTH * pen.scale {
                lines.push(word.to_owned());
            } else {
                lines[line] = longer;
            }
        }
        lines
    };
    let smallest = TITLE_SIZES[TITLE_SIZES.len() - 1];
    TITLE_SIZES
        .into_iter()
        .map(|size| (wrapped(size), size))
        .find(|(lines, size)| {
            let most_lines = if *size > LARGE_TITLE { 3 } else { 4 };
            lines.len() <= most_lines && widest(lines, *size) <= TITLE_WIDTH
        })
        .unwrap_or_else(|| (wrapped(smallest), smallest))
}
