// SPDX-License-Identifier: GPL-3.0-or-later

//! What the engine did and what went wrong, in whole sentences in the
//! language of the window.

use gettextrs::{gettext, ngettext};
use gpxfilm_engine::{
    Error, MadeUpTimes, MapNotice, Notice, Progress, SourceTrouble, Stage, UnusableElevation,
};

use crate::sentences::number;

/// A sentence about a decision of the engine.
pub(crate) struct Said {
    pub(crate) text: String,
    /// The film is not as it was asked for.
    pub(crate) is_warning: bool,
}

pub(crate) fn notice(notice: &Notice) -> Said {
    let is_warning = match notice {
        Notice::MadeUpTimes(_)
        | Notice::FewTimes { .. }
        | Notice::TimesStandStill
        | Notice::UnusableElevation(_)
        | Notice::SparseHeartRate
        | Notice::NoTerrainModel { .. }
        | Notice::UnreadableLabel { .. }
        | Notice::HeicPhoto { .. }
        | Notice::NothingToColorBy
        | Notice::NoPlaceName { .. }
        | Notice::NoIntro => true,
        Notice::Map(notice) => !matches!(
            notice,
            MapNotice::OverpassFailed { .. } | MapNotice::GapsFilledElsewhere { .. }
        ),
        _ => false,
    };
    Said {
        text: notice_sentence(notice),
        is_warning,
    }
}

// “Skipped 4 position spikes.”
fn counted(sentence: &dyn Fn(u32) -> String, count: usize) -> String {
    sentence(count as u32).replace("{n}", &count.to_string())
}

fn notice_sentence(notice: &Notice) -> String {
    match notice {
        Notice::SkippedPointsWithoutPosition { count } => counted(
            &|n| {
                ngettext(
                    "Skipped {n} point with wrong or missing coordinates.",
                    "Skipped {n} points with wrong or missing coordinates.",
                    n,
                )
            },
            *count,
        ),
        Notice::SkippedPointsBeyondMap { count } => counted(
            &|n| {
                ngettext(
                    "Skipped {n} point too near a pole.",
                    "Skipped {n} points too near a pole.",
                    n,
                )
            },
            *count,
        ),
        Notice::SeveralTracks { tracks, .. } => several_tracks(tracks.len()),
        Notice::JoinedTracks { .. } => gettext(
            "Each track starts where the previous \
             one ends, so they are joined into one.",
        ),
        Notice::LongestStretch {
            first, last, of, ..
        } => longest_stretch(*first, *last, *of),
        Notice::ChosenTrack { number, .. } => {
            gettext("The film shows track number {n}.").replace("{n}", &number.to_string())
        }
        Notice::FewTimes { percent } => {
            gettext("Only {n}% of the points have a time, so the film has no times.")
                .replace("{n}", &percent.to_string())
        }
        Notice::MadeUpTimes(why) => made_up_times(why),
        Notice::SkippedPointsWithoutTime { count } => counted(
            &|n| {
                ngettext(
                    "Skipped {n} point without a time or with a wrong one.",
                    "Skipped {n} points without a time or with a wrong one.",
                    n,
                )
            },
            *count,
        ),
        Notice::TimesStandStill => {
            gettext("The times in the file do not move forward, so the film has no times.")
        }
        Notice::SkippedSpikes { count } => counted(
            &|n| {
                ngettext(
                    "Skipped {n} position spike.",
                    "Skipped {n} position spikes.",
                    n,
                )
            },
            *count,
        ),
        Notice::UnusableElevation(why) => unusable_elevation(why),
        Notice::SparseHeartRate => {
            gettext("The heart rate covers too little of the route and is left out.")
        }
        Notice::NoisyElevation { .. } => {
            gettext("The elevation in the file is very noisy, so it is taken from the map.")
        }
        Notice::NoTerrainModel { .. } => gettext(
            "The terrain model along the route could not be \
             downloaded. The ascent is that of the file.",
        ),
        Notice::UnreadableLabel { line } => {
            gettext("This line of the own labels could not be read: {line}").replace("{line}", line)
        }
        Notice::OpenH264 => gettext("The film is encoded with OpenH264."),
        Notice::PhotoOffRoute { name } => gettext(
            "Neither the time nor the position of \
             the photo {name} matches the route.",
        )
        .replace("{name}", name),
        Notice::HeicPhoto { name } => gettext(
            "The photo {name} is left out: HEIC photos need ffmpeg 8.1 \
             or newer with an HEVC decoder. Save it as JPEG.",
        )
        .replace("{name}", name),
        Notice::NothingToColorBy => {
            gettext("The file has nothing to color the route by, so it keeps one color.")
        }
        Notice::NoPlaceName { .. } => gettext("The name of the place could not be downloaded."),
        Notice::NoIntro => {
            gettext("The route takes up too much of its country, so there is no intro.")
        }
        Notice::Map(notice) => map_sentence(notice),
    }
}

fn several_tracks(count: usize) -> String {
    counted(
        &|n| {
            ngettext(
                "The file has {n} track.",
                "The file has {n} tracks. One of them can \
             be chosen in the options of the route.",
                n,
            )
        },
        count,
    )
}

fn longest_stretch(first: usize, last: usize, of: usize) -> String {
    let sentence = gettext(
        "The tracks do not all touch. \
         The film shows the longest stretch: {first}–{last} of {n}.",
    );
    let sentence = sentence.replace("{first}", &first.to_string());
    let sentence = sentence.replace("{last}", &last.to_string());
    sentence.replace("{n}", &of.to_string())
}

fn unusable_elevation(why: &UnusableElevation) -> String {
    match why {
        UnusableElevation::Flat { .. } => gettext(
            "The elevation in the file is the same \
             everywhere, so it is taken from the map.",
        ),
        UnusableElevation::Sparse { .. } | UnusableElevation::Gap { .. } => gettext(
            "Much of the elevation is missing in \
             the file, so it is taken from the map.",
        ),
    }
}

fn made_up_times(why: &MadeUpTimes) -> String {
    let why = match why {
        MadeUpTimes::StartsIn { year } => {
            gettext("they start in {year}").replace("{year}", &year.to_string())
        }
        MadeUpTimes::Gap { days } => {
            gettext("{n} days between points").replace("{n}", &number(*days, 0))
        }
        MadeUpTimes::Speed { km_per_h } => {
            gettext("{n} km/h on average").replace("{n}", &number(*km_per_h, 0))
        }
    };
    gettext(
        "The times in the file look made up ({why}), so the film \
             has no times. They can be kept in the options of the route.",
    )
    .replace("{why}", &why)
}

fn map_sentence(notice: &MapNotice) -> String {
    match notice {
        MapNotice::OverpassFailed { server, .. } => {
            gettext("The OpenStreetMap server {server} did not answer.").replace("{server}", server)
        }
        MapNotice::NoFeatures => gettext(
            "The data of OpenStreetMap could not be \
             downloaded. The map has no roads, lakes and names.",
        ),
        MapNotice::NoAerialPhotos { .. } => gettext(
            "There are no open aerial photos of this \
             country. The film shows satellite imagery.",
        ),
        MapNotice::SatelliteForAerial { trouble: None } => gettext(
            "There are no aerial photos of this \
             place. The film shows satellite imagery.",
        ),
        MapNotice::SatelliteForAerial {
            trouble: Some(trouble),
        } => with_trouble(
            &gettext("The film shows satellite imagery in place of aerial photos."),
            trouble,
        ),
        MapNotice::TerrainForMap { trouble: None } => {
            gettext("The map does not cover this place. The film shows the terrain.")
        }
        MapNotice::TerrainForMap {
            trouble: Some(trouble),
        } => with_trouble(
            &gettext("The film shows the terrain in place of the map."),
            trouble,
        ),
        MapNotice::SourcePassedOver { trouble, used } => with_trouble(
            &gettext("The map comes from another source: {source}.").replace("{source}", used),
            trouble,
        ),
        MapNotice::GapsFilledElsewhere { trouble } => with_trouble(
            &gettext("Another source fills the gaps of the map."),
            trouble,
        ),
    }
}

fn with_trouble(sentence: &str, trouble: &SourceTrouble) -> String {
    let trouble = if trouble.tiles == 0 {
        gettext("The server does not answer.")
    } else {
        gettext("The server did not return {n} of {total} tiles.")
            .replace("{n}", &trouble.missing.to_string())
            .replace("{total}", &trouble.tiles.to_string())
    };
    format!("{sentence} {trouble}")
}

/// What the engine is busy with.
pub(crate) fn progress(progress: &Progress) -> String {
    let doing = match progress.stage {
        Stage::Terrain => gettext("Downloading the terrain model: {done} of {total} tiles"),
        Stage::MapFeatures => gettext("Downloading the data of OpenStreetMap"),
        Stage::MapTiles => gettext("Downloading the map: {done} of {total} tiles"),
        Stage::Background => gettext("Drawing the map"),
        Stage::Intro => gettext("Drawing the maps of the intro: {done} of {total}"),
        Stage::Frames => gettext("Encoding the film"),
        Stage::Saving => gettext("Saving the file"),
    };
    // The one being worked on.
    let at = (progress.done + 1).min(progress.total);
    doing
        .replace("{done}", &at.to_string())
        .replace("{total}", &progress.total.to_string())
}

pub(crate) fn error(error: &Error) -> String {
    match error {
        Error::ReadFile { path, .. } => gettext("The file {path} could not be read.")
            .replace("{path}", &path.display().to_string()),
        Error::WriteFile { path, .. } => gettext("The file {path} could not be written.")
            .replace("{path}", &path.display().to_string()),
        Error::DamagedGzip => gettext("The file is a damaged archive."),
        Error::ZipArchive => {
            gettext("The file is a ZIP archive. Unpack it and choose the GPX file inside.")
        }
        Error::FitFile => gettext("The file is a FIT file. Export the activity as GPX."),
        Error::TcxFile => gettext("The file is a TCX file. Export the activity as GPX."),
        Error::KmlFile => gettext("The file is a KML file. Save the route as GPX."),
        Error::NotGpx { .. } => gettext("The file is not a GPX file."),
        Error::EmptyFile => gettext("The file is empty."),
        Error::DamagedXml { .. } | Error::UnknownEncoding { .. } | Error::WrongEncoding { .. } => {
            gettext("The GPX file is damaged or incomplete.")
        }
        Error::TrackBeyondMap { .. } => {
            gettext("The route lies too near a pole, where the map does not reach.")
        }
        Error::NoValidPosition | Error::TrackWithoutPoints => {
            gettext("The file has no positions. It may be a workout without GPS.")
        }
        Error::OnlyWaypoints => gettext("The file has only single points and no route."),
        Error::NoTrack => gettext("The file has no route."),
        Error::NoSuchTrack { .. } => gettext("The file has no track with this number."),
        Error::OnePoint | Error::OnePlace | Error::NoMovement => {
            gettext("There is no movement in the file, so there is no route to draw.")
        }
        Error::TimeZone { name } => {
            gettext("There is no time zone called {name}.").replace("{name}", name)
        }
        Error::Typeface { path } => gettext("{path} is not a typeface that can be used.")
            .replace("{path}", &path.display().to_string()),
        Error::Logo { path } => gettext("{path} is not a picture that can be used.")
            .replace("{path}", &path.display().to_string()),
        Error::MapAddress => gettext("The address of the map needs {z}, {x} and {y}, or {bbox}."),
        Error::TerrainModel { .. } => gettext(
            "The terrain model could not be \
             downloaded. Check the network connection.",
        ),
        Error::StartFfmpeg { .. } => gettext("The program ffmpeg could not be started."),
        Error::NoEncoder { codec } => gettext("The program ffmpeg cannot make {codec} films.")
            .replace("{codec}", &codec.to_string()),
        Error::NoSuchEncoder { encoder } => {
            gettext("The program ffmpeg has no encoder {name}.").replace("{name}", encoder)
        }
        Error::EncoderOfOtherCodec { encoder, codec } => {
            gettext("The encoder {name} does not make {codec} films.")
                .replace("{name}", encoder)
                .replace("{codec}", &codec.to_string())
        }
        Error::NoHardware { .. } => gettext("The graphics card cannot encode the film."),
        Error::Ffmpeg { .. } => gettext("The program ffmpeg could not make the film."),
        // The rows of the window allow no such values.
        Error::FrameSize { .. }
        | Error::FrameAspect
        | Error::FrameRate
        | Error::DistanceOption
        | Error::AscentOption
        | Error::RouteDuration
        | Error::PhotoDuration
        | Error::OutroDuration
        | Error::IntroDuration
        | Error::IntroRadius
        | Error::IntroLabelDuration
        | Error::StopMinutes
        | Error::LabelSize
        | Error::Cancelled => gettext("One of the options cannot be used."),
    }
}
