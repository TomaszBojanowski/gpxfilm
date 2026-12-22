// SPDX-License-Identifier: GPL-3.0-or-later

use std::io;
use std::path::PathBuf;

use crate::{Codec, TrackKind};

/// Why the engine could not do what it was asked.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file could not be opened or read.
    #[error("cannot read {path}")]
    ReadFile {
        /// The file.
        path: PathBuf,
        /// What the system said.
        source: io::Error,
    },
    /// A file could not be written or given its name.
    #[error("cannot write {path}")]
    WriteFile {
        /// The file.
        path: PathBuf,
        /// What the system said.
        source: io::Error,
    },
    /// The file is a gzip archive that cannot be unpacked.
    #[error("the file is a damaged gzip archive")]
    DamagedGzip,
    /// The file is a ZIP archive, such as an export of Garmin Connect or a KMZ file.
    #[error("the file is a ZIP archive: unpack it and choose the .gpx file")]
    ZipArchive,
    /// The file is a FIT file straight from a watch or a bike computer.
    #[error("the file is a FIT file: export the activity as GPX")]
    FitFile,
    /// The file is a TCX file.
    #[error("the file is a TCX file: export the activity as GPX")]
    TcxFile,
    /// The file is a KML file, such as one from Google Earth.
    #[error("the file is a KML file: save or convert the route as GPX")]
    KmlFile,
    /// The file is XML of another kind.
    #[error("the file is not a GPX file: its root element is <{root}>")]
    NotGpx {
        /// The name of the root element.
        root: String,
    },
    /// The file has nothing in it.
    #[error("the file is empty")]
    EmptyFile,
    /// The file is not well-formed XML, or it is cut short.
    #[error("the file is not valid GPX: the XML is damaged or incomplete ({reason})")]
    DamagedXml {
        /// What is wrong with the XML.
        reason: String,
    },
    /// The file names a character encoding the program does not know.
    #[error("the file uses a character encoding the program cannot read ({encoding})")]
    UnknownEncoding {
        /// The encoding as the file names it.
        encoding: String,
    },
    /// The bytes of the file are not text in the encoding it names.
    #[error("the file is not valid GPX: its characters do not match the encoding {encoding}")]
    WrongEncoding {
        /// The encoding as the file names it.
        encoding: String,
    },
    /// The whole track lies nearer a pole than the map reaches.
    #[error(
        "the track lies beyond {latitude_deg:.0}° north or south, where the map does not reach"
    )]
    TrackBeyondMap {
        /// The latitude the map reaches to, in degrees.
        latitude_deg: f64,
    },
    /// No point of the track has coordinates: probably a workout without GPS.
    #[error("no point of the track has valid coordinates: probably a workout without GPS")]
    NoValidPosition,
    /// The track has no points at all: probably a workout without GPS.
    #[error("the track has no GPS points: probably a workout without GPS")]
    TrackWithoutPoints,
    /// The file has waypoints and no track or route.
    #[error("the file has only single points (wpt), no track or route")]
    OnlyWaypoints,
    /// The file has no track and no route.
    #[error("the file has no track (trkpt) and no route (rtept)")]
    NoTrack,
    /// The track asked for by its number is not in the file.
    #[error("there is no number {number}: the file has {count}")]
    NoSuchTrack {
        /// The number asked for.
        number: usize,
        /// How many tracks or routes the file has.
        count: usize,
        /// Whether they are tracks or routes.
        kind: TrackKind,
    },
    /// The track has a single usable point.
    #[error("the file has only one track point, too few to draw a route")]
    OnePoint,
    /// All the points of the track lie in one place.
    #[error("all track points lie in one place, so there is no route to draw")]
    OnePlace,
    /// The whole recording is one stop.
    #[error("there is no movement on the track: the whole recording is one stop")]
    NoMovement,
    /// The frame has a side that is zero, odd (the film format needs even
    /// sides) or longer than 8192 pixels.
    #[error(
        "the frame size {width}x{height} is not usable: both sides must be even, from 2 to 8192"
    )]
    FrameSize {
        /// The width asked for, in pixels.
        width: u32,
        /// The height asked for, in pixels.
        height: u32,
    },
    /// The distance from the watch is not a number of kilometres above 0, up to 100000.
    #[error("the distance must be a number greater than zero (in km, at most 100000)")]
    DistanceOption,
    /// The ascent from the watch is not a number of metres from 0 to 1000000.
    #[error("the ascent must be a non-negative number (in m, at most 1000000)")]
    AscentOption,
    /// The frame rate is zero.
    #[error("the frame rate must be at least 1 frame per second")]
    FrameRate,
    /// The time for drawing the route is not a positive number of seconds.
    #[error("the route duration must be a positive number of seconds")]
    RouteDuration,
    /// The duration of a photo is out of range.
    #[error("the photo duration must be a positive number of seconds")]
    PhotoDuration,
    /// The duration of the card at the end is out of range.
    #[error("the outro duration must be a number of seconds, at least 0")]
    OutroDuration,
    /// The duration of the flight of the intro is out of range.
    #[error("the intro duration must be a positive number of seconds")]
    IntroDuration,
    /// The radius of the region of the intro is out of range.
    #[error("the intro radius must be a number greater than zero (in km, at most 100)")]
    IntroRadius,
    /// The time the labels of the intro stay is out of range.
    #[error("the intro label duration must be a number from 0.5 to 20 (in seconds)")]
    IntroLabelDuration,
    /// The shortest stop to wait at is out of range.
    #[error("the shortest stop must be a number of minutes, at least 0")]
    StopMinutes,
    /// This ffmpeg has no encoder of the codec.
    #[error("this ffmpeg has no encoder for {codec}")]
    NoEncoder {
        /// The codec.
        codec: Codec,
    },
    /// This ffmpeg does not have the encoder asked for.
    #[error("this ffmpeg has no encoder {encoder}")]
    NoSuchEncoder {
        /// Its name.
        encoder: String,
    },
    /// The encoder asked for does not make the codec asked for.
    #[error("the encoder {encoder} does not make {codec} films")]
    EncoderOfOtherCodec {
        /// The encoder.
        encoder: String,
        /// The codec.
        codec: Codec,
    },
    /// The graphics card cannot encode the film.
    #[error("the graphics card cannot encode the film: {message}")]
    NoHardware {
        /// What ffmpeg said.
        message: String,
    },
    /// The frame is not 16:9.
    #[error("the frame must be 16:9")]
    FrameAspect,
    /// The size of the labels is out of range.
    #[error("the size of the labels must be a number from 0.7 to 2")]
    LabelSize,
    /// The system does not know the time zone.
    #[error("there is no time zone called {name}")]
    TimeZone {
        /// Its name as it was given.
        name: String,
    },
    /// A file is not a typeface the program can use.
    #[error("{path} is not a typeface the program can use (TTF or OTF)")]
    Typeface {
        /// The file.
        path: PathBuf,
    },
    /// The logo is not a picture the program can read.
    #[error("{path} is not a picture the program can read (PNG, JPEG or WebP)")]
    Logo {
        /// The file.
        path: PathBuf,
    },
    /// The address of the map names no tile and no piece of the map.
    #[error("the address of the map needs {{z}}, {{x}} and {{y}}, or {{bbox}}")]
    MapAddress,
    /// The terrain model could not be downloaded.
    #[error("cannot download the terrain model: {reason}")]
    TerrainModel {
        /// What went wrong.
        reason: String,
    },
    /// The ffmpeg program could not be started.
    #[error("cannot start {program}")]
    StartFfmpeg {
        /// The program that was to run.
        program: PathBuf,
        /// What the system said.
        source: io::Error,
    },
    /// ffmpeg ended with an error.
    #[error("ffmpeg failed: {message}")]
    Ffmpeg {
        /// What ffmpeg wrote about it.
        message: String,
    },
    /// The work was stopped on request.
    #[error("stopped")]
    Cancelled,
}
