// SPDX-License-Identifier: GPL-3.0-or-later

/// Whether a file was read as its tracks (`<trk>`) or, having none, as its
/// routes (`<rte>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    /// Recorded tracks.
    Track,
    /// Planned routes.
    Route,
}

/// One track or route of a file that has several.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackSummary {
    /// Its name in the file.
    pub name: Option<String>,
    /// Its length in kilometres.
    pub length_km: f64,
}

/// Why the times of a file look made up by a route planner.
#[derive(Debug, Clone, PartialEq)]
pub enum MadeUpTimes {
    /// The recording starts before the year 2000.
    StartsIn {
        /// The year of the first point.
        year: i64,
    },
    /// Two neighbouring points are more than a week apart.
    Gap {
        /// The longest gap in days.
        days: f64,
    },
    /// The points follow each other faster than anything travels on the ground.
    Speed {
        /// The typical speed between points.
        km_per_h: f64,
    },
}

/// Why the elevation of a file is not used.
#[derive(Debug, Clone, PartialEq)]
pub enum UnusableElevation {
    /// Every point has the same elevation.
    Flat {
        /// That elevation in metres.
        elevation_m: f64,
    },
    /// Too few points have an elevation.
    Sparse {
        /// The share of the points that have one, in percent.
        percent: usize,
    },
    /// A long stretch of the track has no elevation.
    Gap {
        /// The length of the longest such stretch in metres.
        length_m: f64,
    },
}

/// Something the engine did with the data that its user should know about:
/// a decision it took, or data it left out. The engine gives the facts;
/// its caller makes the sentence.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// Points without usable coordinates were left out.
    SkippedPointsWithoutPosition {
        /// How many.
        count: usize,
    },
    /// Points nearer a pole than the map reaches were left out.
    SkippedPointsBeyondMap {
        /// How many.
        count: usize,
    },
    /// The file has several tracks or routes.
    SeveralTracks {
        /// Whether they are tracks or routes.
        kind: TrackKind,
        /// Each of them, in the order of their numbers.
        tracks: Vec<TrackSummary>,
    },
    /// Each track starts where the one before ends, so all of them are drawn as one.
    JoinedTracks {
        /// Whether they are tracks or routes.
        kind: TrackKind,
    },
    /// The tracks do not all touch, so the longest stretch of touching tracks is drawn.
    LongestStretch {
        /// Whether they are tracks or routes.
        kind: TrackKind,
        /// The number of the first track drawn, counted from 1.
        first: usize,
        /// The number of the last track drawn.
        last: usize,
        /// How many tracks the file has.
        of: usize,
    },
    /// The track asked for by its number is drawn.
    ChosenTrack {
        /// Whether it is a track or a route.
        kind: TrackKind,
        /// Its number, counted from 1.
        number: usize,
    },
    /// Too few points have a time, so the track is drawn without times.
    FewTimes {
        /// The share of the points that have a time, in percent.
        percent: usize,
    },
    /// The times look made up, so the track is drawn as a route without times.
    MadeUpTimes(MadeUpTimes),
    /// Points without a time, or with a time that cannot be right, were left out.
    SkippedPointsWithoutTime {
        /// How many.
        count: usize,
    },
    /// No time is later than the one before, so the track is drawn without times.
    TimesStandStill,
    /// Points that jump far off the track and back were left out.
    SkippedSpikes {
        /// How many.
        count: usize,
    },
    /// The elevation of the file is not used.
    UnusableElevation(UnusableElevation),
    /// The heart rate covers too little of the route and is left out.
    SparseHeartRate,
    /// The elevation of the file shakes too much; the ascent is that of
    /// the terrain model.
    NoisyElevation {
        /// The ascent of the elevation in the file, in metres.
        file_m: f64,
        /// The ascent of the terrain model along the track, in metres.
        model_m: f64,
    },
    /// The terrain model along the track could not be downloaded; the
    /// ascent is that of the file, when it has one.
    NoTerrainModel {
        /// What went wrong.
        reason: String,
    },
    /// A line of the file of own labels could not be read.
    UnreadableLabel {
        /// The line.
        line: String,
    },
    /// This ffmpeg has no libx264; the film is made with OpenH264.
    OpenH264,
    /// Neither the time nor the position of a photo matches the route, or
    /// its file does not say them; the film leaves it out.
    PhotoOffRoute {
        /// The name of its file.
        name: String,
    },
    /// A photo in the HEIC format of phones could not be read: its file is
    /// damaged or this ffmpeg is too old; the film leaves it out.
    HeicPhoto {
        /// The name of its file.
        name: String,
    },
    /// The picture in the file of a photo is damaged; the film leaves it
    /// out.
    DamagedPhoto {
        /// The name of its file.
        name: String,
    },
    /// The track has nothing to colour the route by; it keeps one colour.
    NothingToColorBy,
    /// The name of the town for the title could not be had.
    NoPlaceName {
        /// What went wrong.
        reason: String,
    },
    /// The route takes up too much of its country for the flight of the
    /// intro; the film starts on the map of the route.
    NoIntro,
    /// What the map of the film had to do without.
    Map(MapNotice),
}

/// What was wrong with a source of the map: it does not answer, or tiles
/// of it stayed missing after every try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceTrouble {
    /// The credit of the source.
    pub source: String,
    /// The tiles missing; 0 when the server does not answer at all.
    pub missing: u32,
    /// The tiles of the frame; 0 when the server does not answer at all.
    pub tiles: u32,
}

impl std::fmt::Display for SourceTrouble {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Self {
            source,
            missing,
            tiles,
        } = self;
        if *tiles == 0 {
            write!(f, "The server does not answer ({source}).")
        } else {
            write!(
                f,
                "The server did not return {missing} of {tiles} tiles ({source})."
            )
        }
    }
}

impl std::fmt::Display for MadeUpTimes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StartsIn { year } => write!(f, "they start in {year}"),
            Self::Gap { days } => write!(f, "{days:.0} days between points"),
            Self::Speed { km_per_h } => write!(f, "{km_per_h:.0} km/h on average"),
        }
    }
}

impl std::fmt::Display for UnusableElevation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Flat { elevation_m } => write!(
                f,
                "The elevation in the file is the same everywhere ({elevation_m} m), so it is taken from the map."
            ),
            Self::Sparse { percent } => write!(
                f,
                "Much of the elevation is missing from the file (only {percent}% of the points have it), so it is taken from the map."
            ),
            Self::Gap { length_m } => write!(
                f,
                "Much of the elevation is missing from the file (a gap of {length_m:.0} m), so it is taken from the map."
            ),
        }
    }
}

// The ending of a noun after a number.
fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

// The sentences are those of the window, with the details it leaves out.
impl std::fmt::Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SkippedPointsWithoutPosition { count } => write!(
                f,
                "Skipped {count} point{} with wrong or missing coordinates.",
                plural(*count)
            ),
            Self::SkippedPointsBeyondMap { count } => write!(
                f,
                "Skipped {count} point{} too close to a pole.",
                plural(*count)
            ),
            Self::SeveralTracks { tracks, .. } => {
                write!(
                    f,
                    "The file has {} tracks. You can choose one with --track N:",
                    tracks.len()
                )?;
                for (number, track) in (1..).zip(tracks) {
                    let name = track.name.as_deref().unwrap_or("Unnamed");
                    write!(f, "\n  {number}. {name} – {:.1} km", track.length_km)?;
                }
                Ok(())
            }
            Self::JoinedTracks { .. } => write!(
                f,
                "Each track starts where the previous one ends, so they are joined into one."
            ),
            Self::LongestStretch {
                first, last, of, ..
            } => write!(
                f,
                "Not all of the tracks connect. The film shows the longest connected stretch: {first}–{last} of {of}."
            ),
            Self::ChosenTrack { number, .. } => write!(f, "The film shows track number {number}."),
            Self::FewTimes { percent } => write!(
                f,
                "Only {percent}% of the points have a time, so the film has no times."
            ),
            Self::MadeUpTimes(why) => write!(
                f,
                "The times in the file look made up ({why}), so the film has no times. You can keep them with --keep-times."
            ),
            Self::SkippedPointsWithoutTime { count } => write!(
                f,
                "Skipped {count} point{} without a time or with a wrong one.",
                plural(*count)
            ),
            Self::TimesStandStill => write!(
                f,
                "The times in the file do not increase, so the film has no times."
            ),
            Self::SkippedSpikes { count } => {
                write!(f, "Skipped {count} GPS jump{}.", plural(*count))
            }
            Self::UnusableElevation(why) => write!(f, "{why}"),
            Self::SparseHeartRate => write!(
                f,
                "The heart rate covers too little of the route (less than 20%) and is left out."
            ),
            Self::NoisyElevation { file_m, model_m } => write!(
                f,
                "The elevation in the file is very noisy (ascent {file_m:.0} m, {model_m:.0} m by the terrain model), so it is taken from the map."
            ),
            Self::NoTerrainModel { reason } => write!(
                f,
                "The terrain model along the route could not be downloaded ({reason}). The ascent comes from the file."
            ),
            Self::UnreadableLabel { line } => write!(
                f,
                "This line of the custom labels could not be read: {line}"
            ),
            Self::OpenH264 => write!(
                f,
                "The film is encoded with OpenH264 (this ffmpeg has no libx264)."
            ),
            Self::PhotoOffRoute { name } => write!(
                f,
                "Neither the time nor the position of the photo {name} matches the route."
            ),
            Self::HeicPhoto { name } => write!(
                f,
                "The photo {name} could not be read and is left out: its file is damaged or ffmpeg is too old. HEIC photos need ffmpeg 8.1 or newer (with HEVC)."
            ),
            Self::DamagedPhoto { name } => {
                write!(f, "The photo {name} is left out: its file is damaged.")
            }
            Self::NothingToColorBy => write!(
                f,
                "The file has no data to color the route by, so the route has one color."
            ),
            Self::NoPlaceName { reason } => write!(
                f,
                "The name of the place could not be downloaded ({reason})."
            ),
            Self::NoIntro => write!(
                f,
                "The route takes up too much of its country, so there is no intro."
            ),
            Self::Map(notice) => write!(f, "{notice}"),
        }
    }
}

/// What the map of a film had to do without, and what it has instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapNotice {
    /// A server with the data of OpenStreetMap gave none.
    OverpassFailed {
        /// The name of the server.
        server: String,
        /// What it said, or why it said nothing.
        reason: String,
    },
    /// No server gave the data of OpenStreetMap: the map has no roads and lakes.
    NoFeatures,
    /// The country of the track publishes no aerial photos; the map is
    /// satellite imagery.
    NoAerialPhotos {
        /// The country, when the place belongs to one.
        country: Option<String>,
    },
    /// The map is satellite imagery in place of aerial photos: they do not
    /// cover the place, or their server is in trouble.
    SatelliteForAerial {
        /// The trouble, if that is the reason.
        trouble: Option<SourceTrouble>,
    },
    /// The map is the terrain in place of the one asked for.
    TerrainForMap {
        /// The trouble with its server; none when it has no data here.
        trouble: Option<SourceTrouble>,
    },
    /// A source of the map was passed over for a later one.
    SourcePassedOver {
        /// What was wrong with it.
        trouble: SourceTrouble,
        /// The credit of the source used.
        used: String,
    },
    /// A source that was to fill the gaps of the map did not; another one did.
    GapsFilledElsewhere {
        /// What was wrong with it.
        trouble: SourceTrouble,
    },
}

impl std::fmt::Display for MapNotice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OverpassFailed { server, reason } => write!(
                f,
                "The OpenStreetMap server {server} did not answer ({reason})."
            ),
            Self::NoFeatures => write!(
                f,
                "OpenStreetMap data could not be downloaded. The map has no roads, lakes or names."
            ),
            Self::NoAerialPhotos { country } => write!(
                f,
                "There are no open aerial photos of this country ({}). The film shows satellite imagery.",
                country.as_deref().unwrap_or("it could not be determined")
            ),
            Self::SatelliteForAerial { trouble: None } => write!(
                f,
                "There are no aerial photos of this place. The film shows satellite imagery."
            ),
            Self::SatelliteForAerial {
                trouble: Some(trouble),
            } => write!(
                f,
                "The film shows satellite imagery instead of aerial photos. {trouble}"
            ),
            Self::TerrainForMap { trouble: None } => write!(
                f,
                "The map does not cover this place. The film shows the terrain."
            ),
            Self::TerrainForMap {
                trouble: Some(trouble),
            } => write!(
                f,
                "The film shows the terrain instead of the map. {trouble}"
            ),
            Self::SourcePassedOver { trouble, used } => {
                write!(f, "The map comes from another source: {used}. {trouble}")
            }
            Self::GapsFilledElsewhere { trouble } => {
                write!(f, "Another source fills the gaps in the map. {trouble}")
            }
        }
    }
}
