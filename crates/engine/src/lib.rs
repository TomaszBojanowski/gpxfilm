// SPDX-License-Identifier: GPL-3.0-or-later

//! The engine of gpxfilm: from a GPX file to the frames of a film and to
//! the film itself. It has no window and no translations; the command and
//! the app are built on it.

#![warn(missing_docs)]

mod blur;
mod clock;
mod cores;
mod encode;
mod encoder;
mod error;
mod gpx;
mod intro_times;
mod job;
mod map;
mod net;
mod notice;
mod numbers;
mod own_labels;
mod photos;
mod picture;
mod places;
mod projection;
mod scene;
mod settings;
mod sprite;
mod sun;
mod text;
mod texts;
mod timeline;
mod track;
mod view;

pub use cores::leave_a_core;
pub use encode::{export, export_through};
pub use encoder::{Codec, Encoder, Encoding};
pub use error::Error;
pub use job::{Event, Job, Progress, Stage};
pub use map::check::{SourceCheck, check_aerial, check_sources};
pub use net::{Network, Unanswered};
pub use notice::{
    MadeUpTimes, MapNotice, Notice, SourceTrouble, TrackKind, TrackSummary, UnusableElevation,
};
pub use scene::{Frame, Halt, LabelledPlace, Scene, rough_frame};
pub use settings::{ColorBy, FrameSize, LabelStyle, Language, MapKind, MapStyle, Settings};
pub use track::{Track, TrackOptions, read_track};
