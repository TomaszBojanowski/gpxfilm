// SPDX-License-Identifier: GPL-3.0-or-later

//! Numbers, dates and lengths of time as the window writes them.

use gettextrs::{gettext, pgettext};
use gpxfilm_engine::Track;
use gtk::glib;

// Between a number and its unit.
const NARROW_SPACE: char = '\u{202f}';

/// A number with the decimal separator of the language of the window.
pub(crate) fn number(value: f64, decimals: usize) -> String {
    let separator = pgettext("decimal separator", ".");
    format!("{value:.decimals$}").replace('.', &separator)
}

pub(crate) fn with_unit(value: f64, decimals: usize, unit: &str) -> String {
    format!("{}{NARROW_SPACE}{unit}", number(value, decimals))
}

pub(crate) fn kilometres(metres: f64) -> String {
    with_unit(metres / 1000.0, 1, "km")
}

/// “0:27”
pub(crate) fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u32;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The day of a time in seconds since 1970, in the time zone of the system.
pub(crate) fn day(unix_s: i64) -> Option<String> {
    let time = glib::DateTime::from_unix_local(unix_s).ok()?;
    // Translators: a date, as in “14 July 2025” (see g_date_time_format()).
    let day = time.format(&gettext("%-e %B %Y")).ok()?;
    Some(day.into())
}

/// “SLAD.gpx · 7.5 km · 14 July 2025”
pub(crate) fn about_track(file: &str, distance_m: f64, start: Option<i64>) -> String {
    let mut parts = vec![file.to_owned(), kilometres(distance_m)];
    parts.extend(start.and_then(day));
    parts.join(" · ")
}

pub(crate) fn start_of(track: &Track) -> Option<i64> {
    track.start_unix_s().map(|start_s| start_s as i64)
}
