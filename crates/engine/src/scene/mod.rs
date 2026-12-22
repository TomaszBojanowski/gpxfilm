// SPDX-License-Identifier: GPL-3.0-or-later

mod cards;
mod colour;
mod edges;
mod heading;
mod intro;
mod labels;
mod light;
mod minimap;
mod outro;
mod pen;
mod piece;
mod placer;
mod profile;
mod route;
mod series;

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use tiny_skia::{Color, Pixmap};

use crate::intro_times::IntroMoment;
use crate::map::{Background, Country, background, country_at, place_name};
use crate::photos::{Photo, Photos};
use crate::places::{Naming, Place, end_places, places};
use crate::sprite::{DARK, Rgba, line_path, stroke};
use crate::timeline::{Moment, Showing, Timeline, Wait, Waiting, smooth};
use crate::view::{View, pixels_per_design_unit};
use crate::{Error, FrameSize, Job, Network, Notice, Settings, Track, own_labels, sun};
use cards::{Card, Cards};
use colour::RouteColour;
use heading::{Counters, Heading};
use intro::{Camera, Intro};
use labels::{Appearing, Labels, Stop, opacity};
use light::{dimmed, mixed_into};
use outro::Outro;
use pen::Pen;
use profile::Profile;
use route::{Route, RouteLine};
use series::Series;

// The map and the route under a photo.
const LIGHT_UNDER_PHOTO: f64 = 0.36;
// A label is fully there this far after its place, as a share of the route.
const LABEL_THERE: f64 = 0.013;

// Where the light of a map comes from, in degrees from north and above the
// ground; and how low and how high the sun may stand to light one.
const MAP_LIGHT_DEG: (f64, f64) = (315.0, 42.0);
const LOWEST_SUN_DEG: f64 = 15.0;
const HIGHEST_SUN_DEG: f64 = 65.0;

/// One picture of the film.
pub struct Frame {
    pixmap: Pixmap,
}

impl Frame {
    /// The size of the frame.
    #[must_use]
    pub fn size(&self) -> FrameSize {
        FrameSize {
            width: self.pixmap.width(),
            height: self.pixmap.height(),
        }
    }

    /// The pixels row by row from the top, four bytes each: red, green,
    /// blue and an alpha that is always 255.
    #[must_use]
    pub fn rgba(&self) -> &[u8] {
        self.pixmap.data()
    }

    /// Writes the frame as a PNG file.
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn save_png(&self, path: &Path) -> Result<(), Error> {
        self.pixmap
            .save_png(path)
            .map_err(|source| Error::WriteFile {
                path: path.to_owned(),
                source: io::Error::other(source),
            })
    }
}

/// A place labelled along the route.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelledPlace {
    /// Its name on the film.
    pub name: String,
    /// How far along the route it is, in metres as the film shows them.
    pub distance_m: f64,
}

/// What the drawing of the route waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Halt {
    /// A stop on the way.
    Stop,
    /// Photos of one place.
    Photos,
}

/// Everything needed to draw any frame of a film. It does not change once
/// made, so frames can be drawn in any order and on many threads.
pub struct Scene {
    settings: Settings,
    map: Pixmap,
    // The map with everything on it that does not change.
    base: Pixmap,
    credit: String,
    country: Option<String>,
    name_languages: Vec<String>,
    pen: Pen,
    series: Series,
    counters: Counters,
    profile: Profile,
    line: RouteLine,
    route: Route,
    appearing: Vec<Appearing>,
    places: Vec<LabelledPlace>,
    place_shares: Vec<f64>,
    peaks: Vec<String>,
    start_place: Option<(String, f64)>,
    stops: Vec<Stop>,
    photos: Photos,
    cards: Cards,
    intro: Option<Intro>,
    outro: Option<Outro>,
    timeline: Timeline,
}

impl Scene {
    /// The scene of the film of `track`. What the map needs and the cache
    /// of `network` does not have is downloaded; what the film had to do
    /// without goes to `job` as notices.
    ///
    /// # Errors
    ///
    /// When a setting is out of range, when a file the settings name or the
    /// terrain model cannot be had, when the cache cannot be written, and
    /// [`Error::Cancelled`] when `job` was asked to stop.
    pub fn new(
        track: &Track,
        settings: &Settings,
        network: &Network,
        job: &Job,
    ) -> Result<Self, Error> {
        settings.check()?;
        let pen = Pen::new(settings)?;
        let scale = pen.scale;
        let logo = settings.logo.as_deref();
        let logo = logo.map(|path| edges::read_logo(path, scale)).transpose()?;
        let own = match &settings.label_file {
            Some(file) => own_labels::read(file, track, &pen.clock, job)?,
            None => Vec::new(),
        };
        let photos = Photos::find(track, settings, &pen.clock, job)?;
        let (latitude, longitude) = track.projection.position_deg(track.line[0]);
        let country = country_at(latitude, longitude);
        let (town, region) = town(track, settings, network, job)?;
        let view = View::of_route(&track.line, track.projection, settings.size);
        let camera = camera(track, &view, country.as_ref(), settings, job);
        let land = (country.as_ref(), light_deg(track, settings));
        let map = background(&view, camera.is_some(), land, settings, network, job)?;
        let climb = track.climb(|point| f64::from(map.ground_at_m(view.pixel(point))));
        let series = Series::new(track, &climb);
        let credit = pen.texts.credit(&map.credit);

        let mut base = map.pixmap.clone();
        let route = Route::new(track, &view);
        let title = (town.as_deref(), region.as_deref());
        let heading = Heading::new(settings, track, title, &pen);
        heading.lay(&mut base, scale);
        let counters = heading::draw_captions(&mut base, settings, &series, &heading, &pen);
        let colour = RouteColour::new(settings.color, settings.color_by, &series, &pen, job);
        colour.draw_legend(&mut base, &pen);
        let profile = Profile::draw(&mut base, &series, track.distance_m(), settings.color, &pen);
        let mut taken = edges::draw(&mut base, &view, &credit, logo.as_ref(), &pen);
        taken.extend(colour.legend_room());

        let name_languages = name_languages(settings, country.as_ref());
        let naming = Naming {
            languages: &name_languages,
            renamed: &settings.renamed,
            skipped: &settings.skipped,
        };
        let known = places(track, &own, &map.features, &naming);
        let outline = route.outline(scale);
        let photo_shares: Vec<f64> = photos.all().map(|photo| photo.share).collect();
        let labels = Labels {
            track,
            settings,
            view: &view,
            route: &route,
            elevation_m: &climb.elevation_m,
            places: &known,
            features: &map.features,
            naming: &naming,
            country: country.as_ref(),
            photo_shares: &photo_shares,
            pen: &pen,
        }
        .draw(&mut base, &outline, taken);
        let appearing = labels.appearing;
        let place_shares = labels.along.iter().map(|(_, share)| *share).collect();
        let labelled = labelled(track, &labels.along);
        let peaks = labels.peaks.iter().map(|&name| name.to_owned()).collect();
        let start = track.line[0];
        let start_place = end_places(&known, &[start])[0]
            .map(|place| (place.name.clone(), place.point.distance_m(start)));
        let (line, bare) = RouteLine::draw(&mut base, &route, &colour, track.is_loop(), scale);
        let outro = settings.outro.then(|| {
            let texts = (&heading, credit.as_str());
            Outro::new(&map.pixmap, (&line, &bare), &colour, texts, &series, &pen)
        });
        let stops = labels.stops;
        let intro = camera.zip(map.wide).map(|(camera, wide)| {
            let shown = (heading, labels.arriving);
            let look = (settings, &pen);
            Intro::new(camera, shown, wide, land, &naming, look, (network, job))
        });
        let intro = intro.transpose()?;
        let times = intro.as_ref().map(|intro| intro.times(settings));
        let timeline = Timeline::new(settings, times, &waits(&stops, &photos));
        Ok(Self {
            settings: settings.clone(),
            map: map.pixmap,
            base,
            credit,
            country: country.map(|country| country.name),
            counters,
            profile,
            line,
            appearing,
            places: labelled,
            place_shares,
            peaks,
            start_place,
            route,
            series,
            pen,
            name_languages,
            stops,
            photos,
            cards: Cards::new(),
            intro,
            outro,
            timeline,
        })
    }

    /// The credit of the map as the film shows it.
    #[must_use]
    pub fn map_credit(&self) -> &str {
        &self.credit
    }

    /// The country the route starts in; None on the open sea.
    #[must_use]
    pub fn country(&self) -> Option<&str> {
        self.country.as_deref()
    }

    /// Codes of the languages the names of places are taken in, the
    /// preferred one first.
    #[must_use]
    pub fn name_languages(&self) -> &[String] {
        &self.name_languages
    }

    /// The places labelled along the route, in its order.
    #[must_use]
    pub fn places(&self) -> &[LabelledPlace] {
        &self.places
    }

    /// The peaks labelled off the route, the highest first.
    #[must_use]
    pub fn peaks(&self) -> &[String] {
        &self.peaks
    }

    /// The hut or the other named place near the start, and how far from it
    /// it is, in metres.
    #[must_use]
    pub fn start_place(&self) -> Option<(&str, f64)> {
        let (name, off_m) = self.start_place.as_ref()?;
        Some((name, *off_m))
    }

    /// When the whole route has been shown and the card at the end or the
    /// end of the film comes, in seconds.
    #[must_use]
    pub fn route_end_s(&self) -> f64 {
        self.timeline.route_end_s()
    }

    /// When the drawing of the route waits, in seconds of the film.
    #[must_use]
    pub fn halts(&self) -> Vec<(f64, Halt)> {
        let waits = self.timeline.waits();
        waits
            .map(|(at_s, what)| match what {
                Waiting::Stop(_) => (at_s, Halt::Stop),
                Waiting::Photos { .. } => (at_s, Halt::Photos),
            })
            .collect()
    }

    /// The total ascent the film shows, in metres.
    #[must_use]
    pub fn ascent_m(&self) -> f64 {
        self.series.total_ascent_m
    }

    /// The photos in the film.
    #[must_use]
    pub fn photo_count(&self) -> usize {
        self.photos.all().count()
    }

    /// The files in the folder of photos.
    #[must_use]
    pub fn photo_files(&self) -> usize {
        self.photos.files
    }

    /// The stops the film waits at.
    #[must_use]
    pub fn stop_count(&self) -> usize {
        self.stops.len()
    }

    /// How long the film is, in seconds.
    #[must_use]
    pub fn duration_s(&self) -> f64 {
        f64::from(self.frame_count()) / f64::from(self.settings.fps)
    }

    /// The map of the film alone: no route and no texts.
    #[must_use]
    pub fn map(&self) -> Frame {
        Frame {
            pixmap: self.map.clone(),
        }
    }

    /// How many frames the film has.
    #[must_use]
    pub fn frame_count(&self) -> u32 {
        self.timeline.frame_count()
    }

    /// The frames worth looking at, each with its name: of the pause of the
    /// intro over the region `region_all_in`, the first one with everything
    /// in, and `region_peaks`, the last one; `intro_arrived`, where the
    /// camera stops over the route; `arrival_all_in`, the first one with
    /// all the peaks there; `intro_last`, the last one before the intro
    /// dissolves; and `route_first`, the first one of the route.
    #[must_use]
    pub fn moments(&self) -> Vec<(&'static str, u32)> {
        self.timeline.moments()
    }

    pub(crate) fn fps(&self) -> u32 {
        self.settings.fps
    }

    pub(crate) fn size(&self) -> FrameSize {
        self.settings.size
    }

    /// The frame with the whole route drawn.
    #[must_use]
    pub fn last_frame(&self) -> Frame {
        self.route_frame(1.0, None)
    }

    /// Saves pictures for slides in `folder`: the map alone, the frame at
    /// each labelled place and the one with the whole route. Their names are
    /// in the language of the film.
    ///
    /// # Errors
    ///
    /// When a file cannot be written.
    pub fn save_slides(&self, folder: &Path) -> Result<(), Error> {
        fs::create_dir_all(folder).map_err(|source| Error::WriteFile {
            path: folder.to_owned(),
            source,
        })?;
        let texts = self.pen.texts;
        let save = |frame: Frame, number: usize, name: &str| {
            frame.save_png(&folder.join(format!("{number:02}-{name}.png")))
        };
        save(self.map(), 0, texts.map)?;
        for (at, (place, share)) in self.places.iter().zip(&self.place_shares).enumerate() {
            let share = (share + LABEL_THERE).min(1.0);
            save(
                self.route_frame(share, None),
                at + 1,
                &file_name(&place.name),
            )?;
        }
        save(self.last_frame(), 99, texts.end)
    }

    /// The frame shown `at_s` seconds into the film; after its end, the
    /// last one.
    #[must_use]
    pub fn frame_at(&self, at_s: f64) -> Frame {
        self.frame(self.timeline.frame_at(at_s))
    }

    /// Frame number `index` of the film, counted from 0.
    #[must_use]
    pub fn frame(&self, index: u32) -> Frame {
        match self.timeline.moment(index) {
            Moment::Intro(moment) => self.intro_frame(&moment),
            Moment::Route { share, light } => {
                let mut frame = self.route_frame(share, None);
                dimmed(&mut frame.pixmap, light);
                frame
            }
            Moment::Stop {
                stop,
                share,
                part,
                visible,
            } => {
                let stop = &self.stops[stop];
                let clock_s = self.series.times.as_ref().map(|times| {
                    let (arrive_s, leave_s) =
                        (times.arrive_s[stop.vertex], times.leave_s[stop.vertex]);
                    arrive_s + (leave_s - arrive_s) * smooth(part)
                });
                let mut frame = self.route_frame(share, clock_s);
                stop.lay(&mut frame.pixmap, visible);
                frame
            }
            Moment::Photos {
                group,
                share,
                showing,
            } => self.photo_frame(group, share, showing),
            Moment::Outro {
                arrived,
                at_s,
                left_s,
            } => {
                let mut frame = self.last_frame();
                if let Some(outro) = &self.outro {
                    outro.lay(&mut frame.pixmap, arrived, at_s, left_s);
                }
                frame
            }
        }
    }

    fn intro_frame(&self, moment: &IntroMoment) -> Frame {
        let intro = self.intro.as_ref();
        let intro = intro.expect("the timeline has an intro only when the scene does");
        let mut pixmap = intro.frame(moment);
        if moment.route > 0.0 {
            let route = self.route_frame(0.0, None).pixmap;
            mixed_into(&mut pixmap, &route, moment.route);
        }
        Frame { pixmap }
    }

    // The map with the route drawn up to a share of it. At a stop the clock
    // shows `clock_s`, the time since the start of the track.
    fn route_frame(&self, share: f64, clock_s: Option<f64>) -> Frame {
        let mut pixmap = self.base.clone();
        self.line.lay(&mut pixmap, share);
        for appearing in &self.appearing {
            appearing.lay(&mut pixmap, share);
        }
        let places: Vec<(f64, f64)> = self
            .place_shares
            .iter()
            .map(|&from| (from, opacity(from, share)))
            .collect();
        self.profile.lay(&mut pixmap, share, &self.series, &places);
        self.counters
            .lay(&mut pixmap, share, clock_s, &self.series, &self.pen);
        self.line.lay_head(&mut pixmap, self.route.at(share));
        Frame { pixmap }
    }

    // Photos of one place over the dimmed map.
    fn photo_frame(&self, group: usize, share: f64, showing: Showing) -> Frame {
        let mut frame = self.route_frame(share, None);
        let map_light = |visible: f64| 1.0 - (1.0 - LIGHT_UNDER_PHOTO) * visible;
        let mut lay = |light: f64, shown: &[(usize, f64)]| {
            dimmed(&mut frame.pixmap, light);
            for &(photo, visible) in shown {
                self.card(group, photo).lay(&mut frame.pixmap, visible);
            }
        };
        match showing {
            Showing::Edge { photo, visible } => lay(map_light(visible), &[(photo, visible)]),
            Showing::Whole { photo } => lay(LIGHT_UNDER_PHOTO, &[(photo, 1.0)]),
            Showing::Change { photo, next } => {
                lay(LIGHT_UNDER_PHOTO, &[(photo, 1.0 - next), (photo + 1, next)]);
            }
        }
        frame
    }

    fn card(&self, group: usize, photo: usize) -> Arc<Card> {
        self.cards.get((group, photo), || {
            let FrameSize { width, height } = self.settings.size;
            let photo: &Photo = &self.photos.groups[group][photo];
            Card::open(photo, &self.series, (width, height), &self.pen)
        })
    }
}

// The letters and the digits of a name, in small letters, with one hyphen
// for anything between them.
fn file_name(name: &str) -> String {
    name.to_lowercase()
        .split(|letter: char| !letter.is_alphanumeric() && letter != '_')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn labelled(track: &Track, along: &[(&Place, f64)]) -> Vec<LabelledPlace> {
    let places = along.iter().map(|(place, _)| LabelledPlace {
        name: place.name.clone(),
        distance_m: track.shown_m[place.vertex],
    });
    places.collect()
}

// Where the drawing of the route waits, in its order; at one place, for the
// stop first.
fn waits(stops: &[Stop], photos: &Photos) -> Vec<Wait> {
    let stops = stops.iter().enumerate().map(|(at, stop)| Wait {
        share: stop.share,
        what: Waiting::Stop(at),
    });
    let photos = photos.groups.iter().enumerate().map(|(at, group)| Wait {
        share: group[0].share,
        what: Waiting::Photos {
            group: at,
            count: group.len() as u32,
        },
    });
    let mut waits: Vec<Wait> = stops.chain(photos).collect();
    waits.sort_by(|a, b| a.share.total_cmp(&b.share));
    waits
}

// The town and the region for the title, when the film takes it from the
// map.
fn town(
    track: &Track,
    settings: &Settings,
    network: &Network,
    job: &Job,
) -> Result<(Option<String>, Option<String>), Error> {
    if !settings.auto_title || settings.title.is_some() {
        return Ok((None, None));
    }
    let place = place_name(track.middle_deg(), settings.language.code(), network, job)?;
    Ok(place.unwrap_or_else(|reason| {
        job.notice(Notice::NoPlaceName { reason });
        (None, None)
    }))
}

// The camera of the intro, when the film has one.
fn camera(
    track: &Track,
    view: &View,
    country: Option<&Country>,
    settings: &Settings,
    job: &Job,
) -> Option<Camera> {
    if !settings.intro {
        return None;
    }
    let camera = Camera::new(track, view, country);
    if camera.is_none() {
        job.notice(Notice::NoIntro);
    }
    camera
}

fn light_deg(track: &Track, settings: &Settings) -> (f64, f64) {
    let Some(times) = track.times.as_ref().filter(|_| settings.sunlight) else {
        return MAP_LIGHT_DEG;
    };
    let half_way_s = times.start_s + times.total_s() / 2.0;
    let (azimuth, altitude) = sun::position_deg(track.middle_deg(), half_way_s);
    (azimuth, altitude.clamp(LOWEST_SUN_DEG, HIGHEST_SUN_DEG))
}

// The languages the user named, then that of the film; when the user named
// none, also that of the country.
fn name_languages(settings: &Settings, country: Option<&Country>) -> Vec<String> {
    let mut languages = settings.name_languages.clone();
    let film = settings.language.code();
    languages.push(film.into());
    if settings.name_languages.is_empty()
        && let Some(own) = country.and_then(Country::language)
        && own != film
    {
        languages.push(own.into());
    }
    languages
}

impl Background {
    // The elevation of the ground under a place of the frame in pixels.
    fn ground_at_m(&self, (x, y): (f64, f64)) -> f32 {
        let (width, height) = (self.pixmap.width(), self.pixmap.height());
        let pixel = |at: f64, end: u32| (at.max(0.0) as usize).min(end as usize - 1);
        self.ground_m[pixel(y, height) * width as usize + pixel(x, width)]
    }
}

// The ground of a rough frame.
const ROUGH_GROUND: Rgba = [58, 66, 62, u8::MAX];
const ROUGH_CASING: f64 = 10.0;
const ROUGH_LINE: f64 = 6.0;

/// The route alone on an even ground, in its place of the frame: a picture
/// to show at once, before the scene is ready. It needs no map.
#[must_use]
pub fn rough_frame(track: &Track, size: FrameSize, color: [u8; 3]) -> Option<Frame> {
    let mut pixmap = Pixmap::new(size.width, size.height)?;
    let [red, green, blue, alpha] = ROUGH_GROUND;
    pixmap.fill(Color::from_rgba8(red, green, blue, alpha));
    let view = View::of_route(&track.line, track.projection, size);
    let points: Vec<(f64, f64)> = track.line.iter().map(|&point| view.pixel(point)).collect();
    let line = line_path(&points, false)?;
    let scale = pixels_per_design_unit(size);
    let [red, green, blue] = color;
    stroke(&mut pixmap, &line, ROUGH_CASING * scale, DARK);
    stroke(
        &mut pixmap,
        &line,
        ROUGH_LINE * scale,
        [red, green, blue, u8::MAX],
    );
    Some(Frame { pixmap })
}
