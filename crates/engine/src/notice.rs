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
            write!(f, "the server does not answer or returns errors ({source})")
        } else {
            write!(
                f,
                "the server did not return {missing} of {tiles} tiles even after retries ({source})"
            )
        }
    }
}

impl TrackKind {
    fn one(self) -> &'static str {
        match self {
            Self::Track => "track",
            Self::Route => "route",
        }
    }
}

impl std::fmt::Display for MadeUpTimes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StartsIn { year } => write!(f, "start in {year}"),
            Self::Gap { days } => write!(f, "a gap of {days:.0} days between points"),
            Self::Speed { km_per_h } => {
                write!(f, "{km_per_h:.0} km/h on average between points")
            }
        }
    }
}

impl std::fmt::Display for UnusableElevation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Flat { elevation_m } => write!(f, "{elevation_m} m everywhere"),
            Self::Sparse { percent } => {
                write!(f, "only {percent}% of the points have an elevation")
            }
            Self::Gap { length_m } => write!(
                f,
                "a gap in the elevation over {length_m:.0} m of the track"
            ),
        }
    }
}

impl std::fmt::Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SkippedPointsWithoutPosition { count } => {
                write!(
                    f,
                    "Skipped points with wrong or missing coordinates: {count}."
                )
            }
            Self::SkippedPointsBeyondMap { count } => {
                write!(f, "Skipped points off the map, too near a pole: {count}.")
            }
            Self::SeveralTracks { kind, tracks } => {
                write!(f, "The file has {} {}s:", tracks.len(), kind.one())?;
                for (number, track) in (1..).zip(tracks) {
                    let name = track.name.as_deref().unwrap_or("unnamed");
                    write!(f, "\n  {number}. {name} – {:.1} km", track.length_km)?;
                }
                Ok(())
            }
            Self::JoinedTracks { kind } => write!(
                f,
                "Each {0} starts where the previous one ends – joining them into one. Choose one of them with --track N.",
                kind.one()
            ),
            Self::LongestStretch {
                kind, first, last, ..
            } if first == last => write!(
                f,
                "The {0}s do not all touch – drawing the longest stretch: {0} {first}. Choose another with --track N.",
                kind.one()
            ),
            Self::LongestStretch {
                kind, first, last, ..
            } => write!(
                f,
                "The {0}s do not all touch – drawing the longest stretch: {0}s {first}–{last}. Choose another with --track N.",
                kind.one()
            ),
            Self::ChosenTrack { kind, number } => write!(f, "Drawing {} {number}.", kind.one()),
            Self::FewTimes { percent } => {
                write!(
                    f,
                    "Only {percent}% of the points have a time – drawing the track without times."
                )
            }
            Self::MadeUpTimes(why) => write!(
                f,
                "The times in the file look made up ({why}) – drawing the track as a route without times. If they are real, use --keep-times."
            ),
            Self::SkippedPointsWithoutTime { count } => {
                write!(
                    f,
                    "Skipped points without a time or with a wrong time: {count}."
                )
            }
            Self::TimesStandStill => write!(
                f,
                "The times in the file do not move forward – drawing the track without them."
            ),
            Self::SkippedSpikes { count } => write!(
                f,
                "Skipped position spikes (points far off the track): {count}."
            ),
            Self::UnusableElevation(why) => {
                write!(f, "The elevation in the file is not usable ({why}).")
            }
            Self::SparseHeartRate => write!(
                f,
                "The heart rate reading covers less than 20% of the route – leaving it out."
            ),
            Self::NoisyElevation { file_m, model_m } => write!(
                f,
                "The elevation in the file is very noisy (total ascent {file_m:.0} m, {model_m:.0} m by the terrain model) – taking it from the terrain model."
            ),
            Self::NoTerrainModel { reason } => write!(
                f,
                "Could not download the terrain model along the track ({reason}) – taking the ascent from the file alone."
            ),
            Self::UnreadableLabel { line } => write!(f, "Label line not understood: {line}"),
            Self::OpenH264 => write!(f, "This ffmpeg has no libx264 – encoding with libopenh264."),
            Self::PhotoOffRoute { name } => write!(
                f,
                "Skipping the photo {name}: neither its time nor its position matches the route."
            ),
            Self::HeicPhoto { name } => write!(
                f,
                "Skipping the photo {name}: its file is damaged or this ffmpeg is too old for HEIC (it takes 8.1 or newer, with HEVC)."
            ),
            Self::DamagedPhoto { name } => write!(f, "Skipping the damaged photo {name}."),
            Self::NothingToColorBy => write!(
                f,
                "The track has no data to color the route by – keeping one color."
            ),
            Self::NoPlaceName { reason } => write!(f, "Could not get the place name: {reason}"),
            Self::NoIntro => write!(
                f,
                "The route takes up too much of its country – leaving out the intro."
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
            Self::OverpassFailed { server, reason } => {
                write!(f, "OpenStreetMap: {server} failed: {reason}")
            }
            Self::NoFeatures => write!(
                f,
                "No OpenStreetMap data – the map will have no roads and lakes."
            ),
            Self::NoAerialPhotos { country } => write!(
                f,
                "No open aerial photos are known for this country ({}) – using Sentinel-2 satellite imagery.",
                country.as_deref().unwrap_or("it could not be determined")
            ),
            Self::SatelliteForAerial { trouble: None } => write!(
                f,
                "Aerial photos do not cover this place – using Sentinel-2 satellite imagery."
            ),
            Self::SatelliteForAerial {
                trouble: Some(trouble),
            } => write!(
                f,
                "Aerial photos: {trouble} – using Sentinel-2 satellite imagery for the whole frame."
            ),
            Self::TerrainForMap { trouble: None } => write!(
                f,
                "The map does not cover this place – keeping the terrain map."
            ),
            Self::TerrainForMap {
                trouble: Some(trouble),
            } => write!(f, "Map: {trouble} – keeping the terrain map."),
            Self::SourcePassedOver { trouble, used } => {
                write!(f, "Map: {trouble} – using the next source ({used}).")
            }
            Self::GapsFilledElsewhere { trouble } => {
                write!(f, "Map: {trouble} – another source fills the gaps.")
            }
        }
    }
}
