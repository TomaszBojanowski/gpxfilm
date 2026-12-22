// SPDX-License-Identifier: GPL-3.0-or-later

use std::sync::atomic::{AtomicBool, Ordering};

use crate::{Error, MapNotice, Notice};

/// What a longer piece of the work is busy with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The tiles of the terrain model.
    Terrain,
    /// Roads, lakes and places from OpenStreetMap.
    MapFeatures,
    /// The tiles of the map background.
    MapTiles,
    /// The background of the film.
    Background,
    /// The maps the camera of the intro flies over.
    Intro,
    /// The frames given to the encoder.
    Frames,
    /// The end of the file of the film, when all its frames are given.
    Saving,
}

/// How far the work is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// What it is busy with.
    pub stage: Stage,
    /// Tiles or frames done so far.
    pub done: u32,
    /// All of them; 0 when the length of the stage is not known.
    pub total: u32,
}

/// What the engine tells its caller while it works.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Something it did with the data that the user should know about.
    Notice(Notice),
    /// How far the work is.
    Progress(Progress),
}

/// One piece of work of the engine as its caller sees it: where its
/// events go, and the way to stop it.
pub struct Job {
    report: Box<dyn Fn(Event) + Send + Sync>,
    cancelled: AtomicBool,
}

impl Job {
    /// A job that gives its events to `report`. The engine calls `report`
    /// on the thread it works on.
    pub fn new(report: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self {
            report: Box::new(report),
            cancelled: AtomicBool::new(false),
        }
    }

    /// Asks the work to stop. It ends with [`crate::Error::Cancelled`]
    /// within a second and leaves no unfinished file behind.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    // The error that ends a stopped job.
    pub(crate) fn check(&self) -> Result<(), Error> {
        if self.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    pub(crate) fn notice(&self, notice: Notice) {
        (self.report)(Event::Notice(notice));
    }

    pub(crate) fn map_notice(&self, notice: MapNotice) {
        self.notice(Notice::Map(notice));
    }

    pub(crate) fn progress(&self, stage: Stage, done: u32, total: u32) {
        (self.report)(Event::Progress(Progress { stage, done, total }));
    }
}
