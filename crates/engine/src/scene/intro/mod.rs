// SPDX-License-Identifier: GPL-3.0-or-later

// The intro: from the whole country down to the route.

mod camera;
mod levels;
mod region;

use tiny_skia::{PathBuilder, Pixmap};

use super::heading::Heading;
use super::light::dimmed;
use super::pen::Pen;
use super::route::lay_end;
use crate::intro_times::{IntroMoment, IntroTimes, Show, Stopover};
use crate::map::Country;
use crate::places::Naming;
use crate::sprite::{Sprite, stroke};
use crate::timeline::FADE_IN_S;
use crate::view::View;
use crate::{Error, Job, Network, Settings};
pub(super) use camera::Camera;
use levels::Levels;
use region::Region;

// A ring grows around the start of the route, from this radius by so much,
// and fades. In design units.
const CALL_S: f64 = 1.8;
const CALL_RADIUS: f64 = 17.0;
const CALL_GROWTH: f64 = 44.0;
const CALL_WIDTH: f64 = 3.0;
const CALL_OPACITY: f64 = 210.0;
// What comes in rises by this much.
const RISE: f64 = 8.0;

// A place or a peak that comes in during the intro, at its turn.
pub(super) struct Entrant {
    pub(super) turn: u32,
    pub(super) mark: Sprite,
    pub(super) mark_px: (f64, f64),
    pub(super) label: Sprite,
    pub(super) label_px: (f64, f64),
}

impl Entrant {
    fn lay(&self, frame: &mut Pixmap, show: &Show, scale: f64) {
        let (come, visible) = show.come_in(self.turn);
        let lower = (1.0 - come) * RISE * scale;
        for (sprite, (x, y)) in [(&self.mark, self.mark_px), (&self.label, self.label_px)] {
            sprite.lay(frame, (x, y + lower), visible);
        }
    }
}

pub(super) struct Intro {
    camera: Camera,
    levels: Levels,
    region: Option<Region>,
    by_route: Vec<Entrant>,
    heading: Heading,
    colour: [u8; 3],
    scale: f64,
}

impl Intro {
    // `wide` is the map of the route with a margin around the frame, and
    // `by_route` the peaks that come in when the camera is there.
    pub(super) fn new(
        camera: Camera,
        (heading, by_route): (Heading, Vec<Entrant>),
        wide: (Pixmap, View),
        (country, sun_deg): (Option<&Country>, (f64, f64)),
        naming: &Naming,
        (settings, pen): (&Settings, &Pen),
        (network, job): (&Network, &Job),
    ) -> Result<Self, Error> {
        let title = heading.room(pen.scale);
        let region = Region::find(&camera, title, naming, settings, pen, (network, job))?;
        let flight = (&camera, region.as_ref().map(|region| region.way));
        let mut levels = Levels::draw(flight, wide, country, sun_deg, settings, network, job)?;
        if let Some(country) = country {
            let at = country.label_at(camera.route.projection);
            levels.name_country(country.name_in(settings.language), at, camera.start, pen);
        }
        Ok(Self {
            camera,
            levels,
            region,
            by_route,
            heading,
            colour: settings.color,
            scale: pen.scale,
        })
    }

    pub(super) fn times(&self, settings: &Settings) -> IntroTimes {
        let stopover = self.region.as_ref().map(|region| Stopover {
            way: region.way,
            turns: region.turns(),
        });
        IntroTimes::new(settings, stopover, self.by_route.len() as u32)
    }

    pub(super) fn frame(&self, moment: &IntroMoment) -> Pixmap {
        let view = self.camera.view(moment.way);
        let mut frame = self.levels.seen(&view);
        self.heading.lay(&mut frame, self.scale);
        let start = view.pixel(self.camera.start);
        if moment.calls {
            self.call(&mut frame, start, moment.at_s);
        }
        let [red, green, blue] = self.colour;
        lay_end(&mut frame, start, [red, green, blue, u8::MAX], self.scale);
        if let Some((region, show)) = self.region.as_ref().zip(moment.region) {
            for entrant in &region.entrants {
                entrant.lay(&mut frame, &show, self.scale);
            }
        }
        if let Some(show) = moment.by_route {
            for entrant in &self.by_route {
                entrant.lay(&mut frame, &show, self.scale);
            }
        }
        dimmed(&mut frame, (moment.at_s / FADE_IN_S).min(1.0));
        frame
    }

    // A ring that grows around a point and fades, over and over.
    fn call(&self, frame: &mut Pixmap, (x, y): (f64, f64), at_s: f64) {
        let part = at_s % CALL_S / CALL_S;
        // The ring lies inside its radius.
        let radius = CALL_RADIUS + CALL_GROWTH * part - CALL_WIDTH / 2.0;
        let opacity = (CALL_OPACITY * (1.0 - part)) as u8;
        let [red, green, blue] = self.colour;
        let circle = PathBuilder::from_circle(x as f32, y as f32, (radius * self.scale) as f32);
        if let Some(circle) = circle {
            let colour = [red, green, blue, opacity];
            stroke(frame, &circle, CALL_WIDTH * self.scale, colour);
        }
    }
}
