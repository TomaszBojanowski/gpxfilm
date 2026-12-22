// SPDX-License-Identifier: GPL-3.0-or-later

//! The GPX files opened last, for the start page.

use std::path::{Path, PathBuf};

use gpxfilm_engine::Track;
use gtk::gio;
use gtk::prelude::*;

use crate::config::BASE_ID;
use crate::sentences::{about_track, start_of};

const KEY: &str = "recent-files";
const MOST: usize = 5;

pub(crate) struct Recent {
    pub(crate) gpx: PathBuf,
    pub(crate) title: String,
    distance_m: f64,
    start: Option<i64>,
}

// As the settings keep it; a track without times starts at i64::MIN.
type Kept = (String, String, f64, i64);

impl Recent {
    pub(crate) fn of(gpx: &Path, track: &Track) -> Self {
        Self {
            gpx: gpx.to_owned(),
            title: track.title().to_owned(),
            distance_m: track.distance_m(),
            start: start_of(track),
        }
    }

    /// Those that are still there, the last one first.
    pub(crate) fn all() -> Vec<Self> {
        let kept: Vec<Kept> = gio::Settings::new(BASE_ID).get(KEY);
        let all = kept
            .into_iter()
            .map(|(gpx, title, distance_m, start)| Self {
                gpx: gpx.into(),
                title,
                distance_m,
                start: (start != i64::MIN).then_some(start),
            });
        all.filter(|recent| recent.gpx.is_file()).collect()
    }

    /// Puts it before the others.
    pub(crate) fn remember(self) {
        // A name that is no text cannot be kept in the settings.
        let Some(gpx) = self.gpx.to_str().map(str::to_owned) else {
            return;
        };
        let settings = gio::Settings::new(BASE_ID);
        let mut kept: Vec<Kept> = settings.get(KEY);
        kept.retain(|(other, ..)| *other != gpx);
        let start = self.start.unwrap_or(i64::MIN);
        kept.insert(0, (gpx, self.title, self.distance_m, start));
        kept.truncate(MOST);
        if let Err(error) = settings.set(KEY, kept) {
            gtk::glib::g_warning!("gpxfilm", "cannot keep the list of files: {error}");
        }
    }

    pub(crate) fn about(&self) -> String {
        let file = self.gpx.file_name().unwrap_or_default().to_string_lossy();
        about_track(&file, self.distance_m, self.start)
    }
}
