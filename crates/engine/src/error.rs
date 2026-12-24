// SPDX-License-Identifier: GPL-3.0-or-later

use std::io;
use std::path::PathBuf;

use crate::{Codec, TrackKind};

/// Why the engine could not do what it was asked.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file could not be opened or read.
    #[error("The file {path} could not be read.")]
    ReadFile {
        /// The file.
        path: PathBuf,
        /// What the system said.
        source: io::Error,
    },
    /// A file could not be written or given its name.
    #[error("The file {path} could not be written.")]
    WriteFile {
        /// The file.
        path: PathBuf,
        /// What the system said.
        source: io::Error,
    },
    /// The file is a gzip archive that cannot be unpacked.
    #[error("The file is a damaged archive (gzip).")]
    DamagedGzip,
    /// The file is a ZIP archive, such as an export of Garmin Connect or a KMZ file.
    #[error("The file is a ZIP archive. Unpack it and choose the GPX file inside.")]
    ZipArchive,
    /// The file is a FIT file straight from a watch or a bike computer.
    #[error("The file is a FIT file. Export the activity as GPX.")]
    FitFile,
    /// The file is a TCX file.
    #[error("The file is a TCX file. Export the activity as GPX.")]
    TcxFile,
    /// The file is a KML file, such as one from Google Earth.
    #[error("The file is a KML file. Save the route as GPX.")]
    KmlFile,
    /// The file is XML of another kind.
    #[error("The file is not a GPX file (its root element is <{root}>).")]
    NotGpx {
        /// The name of the root element.
        root: String,
    },
    /// The file has nothing in it.
    #[error("The file is empty.")]
    EmptyFile,
    /// The file is not well-formed XML, or it is cut short.
    #[error("The GPX file is damaged or incomplete ({reason}).")]
    DamagedXml {
        /// What is wrong with the XML.
        reason: String,
    },
    /// The file names a character encoding the program does not know.
    #[error("The GPX file is damaged or incomplete (unknown character encoding {encoding}).")]
    UnknownEncoding {
        /// The encoding as the file names it.
        encoding: String,
    },
    /// The bytes of the file are not text in the encoding it names.
    #[error(
        "The GPX file is damaged or incomplete (its characters do not match the encoding {encoding})."
    )]
    WrongEncoding {
        /// The encoding as the file names it.
        encoding: String,
    },
    /// The whole track lies nearer a pole than the map reaches.
    #[error(
        "The route is too close to a pole, where the map does not reach (beyond {latitude_deg:.0}° north or south)."
    )]
    TrackBeyondMap {
        /// The latitude the map reaches to, in degrees.
        latitude_deg: f64,
    },
    /// No point of the track has coordinates: probably a workout without GPS.
    #[error("The file has no positions. It may be a workout without GPS.")]
    NoValidPosition,
    /// The track has no points at all: probably a workout without GPS.
    #[error("The file has no positions. It may be a workout without GPS.")]
    TrackWithoutPoints,
    /// The file has waypoints and no track or route.
    #[error("The file has only single points and no route.")]
    OnlyWaypoints,
    /// The file has no track and no route.
    #[error("The file has no route.")]
    NoTrack,
    /// The track asked for by its number is not in the file.
    #[error("The file has no track with this number ({number}, the last one is {count}).")]
    NoSuchTrack {
        /// The number asked for.
        number: usize,
        /// How many tracks or routes the file has.
        count: usize,
        /// Whether they are tracks or routes.
        kind: TrackKind,
    },
    /// The track has a single usable point.
    #[error(
        "There is no movement in the file, so there is no route to draw (it has only one point)."
    )]
    OnePoint,
    /// All the points of the track lie in one place.
    #[error(
        "There is no movement in the file, so there is no route to draw (all points lie in one place)."
    )]
    OnePlace,
    /// The whole recording is one stop.
    #[error(
        "There is no movement in the file, so there is no route to draw (the whole recording is one stop)."
    )]
    NoMovement,
    /// The frame has a side that is zero, odd (the film format needs even
    /// sides) or longer than 8192 pixels.
    #[error("The size {width}x{height} cannot be used: both sides must be even, from 2 to 8192.")]
    FrameSize {
        /// The width asked for, in pixels.
        width: u32,
        /// The height asked for, in pixels.
        height: u32,
    },
    /// The distance from the watch is not a number of kilometres above 0, up to 100000.
    #[error("The distance must be a number greater than zero (in km, at most 100000).")]
    DistanceOption,
    /// The ascent from the watch is not a number of metres from 0 to 1000000.
    #[error("The ascent must be a non-negative number (in m, at most 1000000).")]
    AscentOption,
    /// The frame rate is zero.
    #[error("The frame rate must be at least 1 frame per second.")]
    FrameRate,
    /// The time for drawing the route is not a positive number of seconds.
    #[error("The route duration must be a positive number of seconds.")]
    RouteDuration,
    /// The duration of a photo is out of range.
    #[error("The photo duration must be a positive number of seconds.")]
    PhotoDuration,
    /// The duration of the card at the end is out of range.
    #[error("The outro duration must be a number of seconds, at least 0.")]
    OutroDuration,
    /// The duration of the flight of the intro is out of range.
    #[error("The intro duration must be a positive number of seconds.")]
    IntroDuration,
    /// The radius of the region of the intro is out of range.
    #[error("The intro radius must be a number greater than zero (in km, at most 100).")]
    IntroRadius,
    /// The time the labels of the intro stay is out of range.
    #[error("The intro label duration must be a number from 0.5 to 20 (in seconds).")]
    IntroLabelDuration,
    /// The shortest stop to wait at is out of range.
    #[error("The shortest stop must be a number of minutes, at least 0.")]
    StopMinutes,
    /// This ffmpeg has no encoder of the codec.
    #[error("ffmpeg cannot make {codec} films.")]
    NoEncoder {
        /// The codec.
        codec: Codec,
    },
    /// This ffmpeg does not have the encoder asked for.
    #[error("ffmpeg has no encoder named {encoder}.")]
    NoSuchEncoder {
        /// Its name.
        encoder: String,
    },
    /// The encoder asked for does not make the codec asked for.
    #[error("The encoder {encoder} does not make {codec} films.")]
    EncoderOfOtherCodec {
        /// The encoder.
        encoder: String,
        /// The codec.
        codec: Codec,
    },
    /// The graphics card cannot encode the film.
    #[error("The graphics card cannot encode the film: {message}")]
    NoHardware {
        /// What ffmpeg said.
        message: String,
    },
    /// The frame is not 16:9.
    #[error("The frame must be 16:9.")]
    FrameAspect,
    /// The size of the labels is out of range.
    #[error("The size of the labels must be a number from 0.7 to 2.")]
    LabelSize,
    /// The system does not know the time zone.
    #[error("There is no time zone called {name}.")]
    TimeZone {
        /// Its name as it was given.
        name: String,
    },
    /// A file is not a typeface the program can use.
    #[error("{path} is not a usable font (TTF or OTF).")]
    Typeface {
        /// The file.
        path: PathBuf,
    },
    /// The logo is not a picture the program can read.
    #[error("{path} is not a usable picture (PNG, JPEG or WebP).")]
    Logo {
        /// The file.
        path: PathBuf,
    },
    /// The address of the map names no tile and no piece of the map.
    #[error("The address of the map needs {{z}}, {{x}} and {{y}}, or {{bbox}}.")]
    MapAddress,
    /// The terrain model could not be downloaded.
    #[error("The terrain model could not be downloaded ({reason}). Check the network connection.")]
    TerrainModel {
        /// What went wrong.
        reason: String,
    },
    /// The ffmpeg program could not be started.
    #[error("ffmpeg could not be started.")]
    StartFfmpeg {
        /// The program that was to run.
        program: PathBuf,
        /// What the system said.
        source: io::Error,
    },
    /// ffmpeg ended with an error.
    #[error("ffmpeg could not make the film: {message}")]
    Ffmpeg {
        /// What ffmpeg wrote about it.
        message: String,
    },
    /// The work was stopped on request.
    #[error("Stopped.")]
    Cancelled,
}
