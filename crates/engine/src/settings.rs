// SPDX-License-Identifier: GPL-3.0-or-later

use std::ops::RangeInclusive;
use std::path::PathBuf;

use crate::Error;

// An 8K film. Frames are drawn a batch at a time, and a batch of much larger
// ones does not fit in memory.
const MAX_SIDE_PX: u32 = 8192;
// The layout of a frame is made for this shape.
const ASPECT: f64 = 16.0 / 9.0;
const ASPECT_TOLERANCE: f64 = 0.01;
// No part of a film lasts longer than a day.
const LONGEST_S: f64 = 86_400.0;
const LABEL_SIZES: RangeInclusive<f64> = 0.7..=2.0;
const LARGEST_INTRO_RADIUS_KM: f64 = 100.0;
const INTRO_LABEL_S: RangeInclusive<f64> = 0.5..=20.0;

/// The size of a frame in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameSize {
    /// Pixels across.
    pub width: u32,
    /// Pixels down.
    pub height: u32,
}

/// The map in the background of a film.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum MapKind {
    /// The terrain, drawn from its elevation.
    #[default]
    Terrain,
    /// A hiking map, OpenTopoMap.
    Topo,
    /// Satellite imagery, Sentinel-2.
    Satellite,
    /// The official aerial photos of the country of the route.
    Aerial,
    /// The tiles at an address with `{z}`, `{x}` and `{y}`, or the WMS at
    /// one with `{bbox}`, `{width}` and `{height}`.
    Tiles(String),
}

/// The colours of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapStyle {
    /// As they are.
    #[default]
    Natural,
    /// Cool and dim.
    Night,
    /// Bright, with less contrast.
    Light,
    /// Black and white.
    Gray,
}

/// The language of the texts on the film.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    /// English.
    #[default]
    English,
    /// Polish.
    Polish,
}

impl Language {
    /// Its code (ISO 639-1): "en" or "pl".
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Polish => "pl",
        }
    }
}

/// How the labels of the map look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabelStyle {
    /// Text on a dark glow.
    Plain,
    /// The same with a thick dark outline.
    #[default]
    Strong,
    /// Text on a dark badge.
    Badges,
}

/// What the colour of the route shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorBy {
    /// How steep it is.
    Slope,
    /// The speed on the way, without the stops.
    Speed,
    /// The heart rate.
    HeartRate,
    /// The elevation.
    Elevation,
}

/// What decides how the film looks.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The size of every frame; 16:9.
    pub size: FrameSize,
    /// Frames per second.
    pub fps: u32,
    /// How long the route takes to draw, in seconds.
    pub route_duration_s: f64,

    /// Start with the whole country, from which the camera flies down to the
    /// route.
    pub intro: bool,
    /// How long that flight takes without its pause, in seconds.
    pub intro_duration_s: f64,
    /// The most peaks in the pause over the region, and when the camera is
    /// over the route; 0 for none.
    pub intro_peaks: usize,
    /// The most cities, towns and villages in that pause; 0 for none.
    pub intro_places: usize,
    /// How far from the start of the route these peaks and places lie at
    /// most, in kilometres, up to 100.
    pub intro_radius_km: f64,
    /// How long all the labels over the region stay once they are in, in
    /// seconds, from 0.5 to 20; about 1.3 without it.
    pub intro_region_label_s: Option<f64>,
    /// The same for the peaks when the camera is over the route; about 0.8
    /// without it.
    pub intro_route_label_s: Option<f64>,

    /// The film waits at the stops of at least this many minutes; 0 for none.
    pub stop_minutes: f64,
    /// A folder with photos taken on the way; each appears where it was
    /// taken.
    pub photos: Option<PathBuf>,
    /// How long each photo is shown, in seconds.
    pub photo_duration_s: f64,
    /// The correction of the clock of the camera, in seconds: above 0 when
    /// it was late.
    pub photo_offset_s: f64,
    /// The most photos in the film; 0 for all.
    pub photo_limit: usize,
    /// End with a card with the numbers of the track.
    pub outro: bool,
    /// How long that card lasts, in seconds.
    pub outro_duration_s: f64,

    /// The map in the background.
    pub map: MapKind,
    /// The colours of the map.
    pub map_style: MapStyle,
    /// Whether to use the data of OpenStreetMap: roads and lakes on the
    /// map, names of places and peaks.
    pub map_features: bool,
    /// Light the map from where the sun stood halfway along the route.
    pub sunlight: bool,

    /// The title, its lines separated by line breaks; the name of the
    /// track when there is none.
    pub title: Option<String>,
    /// The line under the title; the date of the track when there is none.
    pub subtitle: Option<String>,
    /// Without a title of its own, the film takes the name of the town.
    pub auto_title: bool,
    /// The language of the texts.
    pub language: Language,
    /// The time zone of the date and of the times, such as "Europe/Rome";
    /// that of the system when there is none.
    pub time_zone: Option<String>,
    /// A file with the typeface of the title and of the numbers.
    pub font: Option<PathBuf>,
    /// A picture for the top right corner of the frame.
    pub logo: Option<PathBuf>,

    /// The colour of the route: red, green, blue.
    pub color: [u8; 3],
    /// What the colour of the route shows, in place of one colour.
    pub color_by: Option<ColorBy>,
    /// Markers of the kilometres along the route.
    pub km_markers: bool,
    /// The time of day, the elevation, the speed and the heart rate as the
    /// route is drawn.
    pub counters: bool,

    /// Whether the labels of the start and of the finish have the elevation.
    pub end_elevation: bool,
    /// Whether they have the name of a hut or of another place near by.
    pub end_names: bool,
    /// The most places to label along the route.
    pub places: usize,
    /// The most peaks to label off the route.
    pub peaks: usize,
    /// How the labels look.
    pub label_style: LabelStyle,
    /// How large the labels are, from 0.7 to 2.
    pub label_size: f64,
    /// Codes of the languages to take names from the map in, the preferred
    /// one first; when there are none, those of the film and of the country.
    pub name_languages: Vec<String>,
    /// Names to change, each with its new one.
    pub renamed: Vec<(String, String)>,
    /// Places whose name has one of these texts in it are not labelled.
    pub skipped: Vec<String>,
    /// A file with the user's own labels, one a line: "46.6187, 12.3085
    /// Name", "3.2 km Name" or "12:39 Name".
    pub label_file: Option<PathBuf>,
    /// Names of lakes and towns in the background of the map.
    pub background_names: bool,
    /// A small outline of the country in a corner of the map.
    pub minimap: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            size: FrameSize {
                width: 3840,
                height: 2160,
            },
            fps: 60,
            route_duration_s: 16.0,
            intro: false,
            intro_duration_s: 6.5,
            intro_peaks: 5,
            intro_places: 4,
            intro_radius_km: 20.0,
            intro_region_label_s: None,
            intro_route_label_s: None,
            stop_minutes: 5.0,
            photos: None,
            photo_duration_s: 2.5,
            photo_offset_s: 0.0,
            photo_limit: 15,
            outro: false,
            outro_duration_s: 5.0,
            map: MapKind::default(),
            map_style: MapStyle::default(),
            map_features: true,
            sunlight: false,
            title: None,
            subtitle: None,
            auto_title: false,
            language: Language::default(),
            time_zone: None,
            font: None,
            logo: None,
            color: [0xE5, 0x20, 0x2E],
            color_by: None,
            km_markers: false,
            counters: false,
            end_elevation: true,
            end_names: true,
            places: 6,
            peaks: 3,
            label_style: LabelStyle::default(),
            label_size: 1.0,
            name_languages: Vec::new(),
            renamed: Vec::new(),
            skipped: Vec::new(),
            label_file: None,
            background_names: false,
            minimap: false,
        }
    }
}

impl Settings {
    pub(crate) fn check(&self) -> Result<(), Error> {
        let FrameSize { width, height } = self.size;
        if width == 0
            || height == 0
            || width % 2 == 1
            || height % 2 == 1
            || width.max(height) > MAX_SIDE_PX
        {
            return Err(Error::FrameSize { width, height });
        }
        let aspect = f64::from(width) / f64::from(height);
        if (aspect - ASPECT).abs() > ASPECT_TOLERANCE {
            return Err(Error::FrameAspect);
        }
        if self.fps == 0 {
            return Err(Error::FrameRate);
        }
        if !(self.route_duration_s > 0.0 && self.route_duration_s <= LONGEST_S) {
            return Err(Error::RouteDuration);
        }
        if !(self.intro_duration_s > 0.0 && self.intro_duration_s <= LONGEST_S) {
            return Err(Error::IntroDuration);
        }
        if !(self.intro_radius_km > 0.0 && self.intro_radius_km <= LARGEST_INTRO_RADIUS_KM) {
            return Err(Error::IntroRadius);
        }
        let mut labels_s = [self.intro_region_label_s, self.intro_route_label_s]
            .into_iter()
            .flatten();
        if labels_s.any(|label_s| !INTRO_LABEL_S.contains(&label_s)) {
            return Err(Error::IntroLabelDuration);
        }
        if !(self.photo_duration_s > 0.0 && self.photo_duration_s <= LONGEST_S) {
            return Err(Error::PhotoDuration);
        }
        if !(0.0..=LONGEST_S).contains(&self.outro_duration_s) {
            return Err(Error::OutroDuration);
        }
        if !(0.0..=f64::MAX).contains(&self.stop_minutes) {
            return Err(Error::StopMinutes);
        }
        if !LABEL_SIZES.contains(&self.label_size) {
            return Err(Error::LabelSize);
        }
        if let MapKind::Tiles(url) = &self.map
            && !url.contains("{bbox}")
            && !(url.contains("{z}") && url.contains("{x}"))
        {
            return Err(Error::MapAddress);
        }
        Ok(())
    }
}
