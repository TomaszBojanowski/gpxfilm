// SPDX-License-Identifier: GPL-3.0-or-later

// The labels of the map: the ends of the route, the places along it, the
// peaks around it and the names in the background. Where each stands is
// decided before anything is drawn.

use tiny_skia::Pixmap;

use super::intro::Entrant;
use super::minimap;
use super::pen::{Face, Pen};
use super::placer::{APART, MAP, Placer, Room, Search, Side};
use super::route::Route;
use crate::map::{Country, Feature};
use crate::places::{Naming, Place, PlaceKind, end_places};
use crate::sprite::{
    Align, DARK, MUTED, Rgba, Row, Sprite, WHITE, disc, fill, polygon, rounded, text_size_px,
    text_sprite,
};
use crate::view::{ROUTE_BOX, View};
use crate::{Settings, Track};

// Labels appear over this share of the route.
const FADE: f64 = 0.012;
// Names longer than this many characters take two lines; in the background
// a shorter one does.
pub(super) const LONG_NAME: usize = 19;
const LONG_BACKGROUND_NAME: usize = 16;

// A place is labelled when it is this far from the ends of the route and
// from the place before, as shares of the route; one of the user's own may
// be nearer.
const FROM_ENDS: f64 = 0.05;
const OWN_FROM_ENDS: f64 = 0.01;
const FROM_OTHERS: f64 = 0.07;
const OWN_FROM_OTHERS: f64 = 0.02;

// In design units: the room of the marks on the line; a kilometre marker
// is left out this near to a place or to an end; peaks stand apart from
// each other and at most a little outside the part of the frame for the
// route.
const END_ROOM: f64 = 15.0;
const PLACE_ROOM: f64 = 11.0;
const KM_FROM_PLACE: f64 = 20.0;
const KM_FROM_END: f64 = 26.0;
const PEAKS_APART: f64 = 70.0;
// The side of the picture of a peak, in design units.
pub(super) const PEAK_SIDE: f64 = 24.0;
// A peak this near to the route is a place along it.
const PEAK_OFF_M: f64 = 150.0;

const MOST_BACKGROUND_NAMES: usize = 8;
const LAKE_NAME: Rgba = [196, 226, 240, 235];
const TOWN_NAME: Rgba = [236, 236, 230, 225];

// Corners for the small map, the first free one is taken; and its least
// gap to the route.
const MINIMAP_CORNERS: [(f64, f64); 4] = [
    (1728.0, 64.0),
    (1728.0, 780.0),
    (770.0, 64.0),
    (770.0, 830.0),
];
const MINIMAP_GAP: f64 = 14.0;

// Arrows beside the route: about these shares of it, at the best place
// nearby.
const ARROWS: [f64; 4] = [0.10, 0.36, 0.62, 0.87];
const ARROW_OFF: f64 = 24.0;
const ARROW_ROOM: f64 = 11.0;
const ARROW_APART: f64 = 10.0;
const ARROW_GAP: f64 = 7.0;

const STOP_SEARCH: Search = Search {
    distances: &[26.0, 40.0, 58.0, 80.0],
    gap: 9.0,
    ..Search::WIDE
};
// The label of a stop without room for it goes this far above its place.
const STOP_ABOVE: f64 = 62.0;

const PLACE_SEARCH: Search = Search {
    distances: &[20.0, 30.0, 44.0, 62.0],
    rounds: &[1.0, 0.6],
    ..Search::WIDE
};
const PEAK_SEARCH: Search = Search {
    sides: &[Side::South, Side::North],
    distances: &[16.0, 24.0],
    gap: 8.0,
    rounds: &[1.0],
};
// Beside the mark when there is no room above or below.
const PEAK_SIDE_SEARCH: Search = Search {
    sides: &[Side::East, Side::West],
    ..PEAK_SEARCH
};
const BACKGROUND_SEARCH: Search = Search {
    sides: &[Side::South, Side::North, Side::East, Side::West],
    distances: &[3.0, 14.0, 26.0],
    ..PEAK_SEARCH
};

// How the elevation and the times of an end of the route are written: on
// one line; the times on a line of their own; or the times alone, only to
// see what else finds room then.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EndForm {
    Wide,
    Narrow,
    TimesOnly,
}

// What the labels are made from.
pub(super) struct Labels<'a> {
    pub(super) track: &'a Track,
    pub(super) settings: &'a Settings,
    pub(super) view: &'a View,
    pub(super) route: &'a Route,
    // At each vertex of the line.
    pub(super) elevation_m: &'a [f64],
    pub(super) places: &'a [Place],
    pub(super) features: &'a [Feature],
    pub(super) naming: &'a Naming<'a>,
    pub(super) country: Option<&'a Country>,
    // Where on the route the photos were taken.
    pub(super) photo_shares: &'a [f64],
    pub(super) pen: &'a Pen,
}

#[derive(Clone)]
enum Picture<'a> {
    Text(Vec<Row<'a>>, Align),
    Place,
    Kilometre(u32),
    Peak,
    Photo,
    // Where it points, as a vector of length 1.
    Arrow((f64, f64)),
    Minimap,
}

#[derive(Clone)]
struct Mark<'a> {
    // The share of the route at which it appears; None is always there.
    from: Option<f64>,
    picture: Picture<'a>,
    // The top left corner in pixels.
    at_px: (f64, f64),
}

// A peak that comes in at the end of the intro.
struct Arriving<'a> {
    name: &'a str,
    elevation_m: f64,
    mark: Mark<'a>,
    label: Mark<'a>,
}

// One way to lay out all the labels.
struct Layout<'a> {
    placer: Placer<'a>,
    marks: Vec<Mark<'a>>,
    // The ends whose label found room.
    ends: Vec<bool>,
    // The places along the route, each with its share of it.
    along: Vec<(&'a Place, f64)>,
    peaks: Vec<&'a str>,
    // The highest first.
    arriving: Vec<Arriving<'a>>,
    background: Vec<String>,
}

// A picture that appears as the route is drawn.
pub(super) struct Appearing {
    from: f64,
    sprite: Sprite,
    at_px: (f64, f64),
}

// A stop the film waits at, and the label it shows meanwhile.
pub(super) struct Stop {
    pub(super) vertex: usize,
    pub(super) share: f64,
    label: Sprite,
    at_px: (f64, f64),
}

impl Stop {
    pub(super) fn lay(&self, frame: &mut Pixmap, visible: f64) {
        self.label.lay(frame, self.at_px, visible);
    }
}

// The labels of a film: what appears along the route, and what they name.
pub(super) struct Placed<'a> {
    pub(super) appearing: Vec<Appearing>,
    pub(super) stops: Vec<Stop>,
    pub(super) along: Vec<(&'a Place, f64)>,
    pub(super) peaks: Vec<&'a str>,
    pub(super) arriving: Vec<Entrant>,
}

impl Appearing {
    pub(super) fn lay(&self, frame: &mut Pixmap, share: f64) {
        self.sprite
            .lay(frame, self.at_px, opacity(self.from, share));
    }
}

// How far what appears at `from` is visible at a share of the route.
pub(super) fn opacity(from: f64, share: f64) -> f64 {
    ((share - from) / FADE).clamp(0.0, 1.0)
}

impl<'a> Labels<'a> {
    // Draws the labels that are always there on `base`. `taken` is what
    // the frame holds before them.
    pub(super) fn draw(
        &self,
        base: &mut Pixmap,
        outline: &'a [(f64, f64)],
        taken: Vec<Room>,
    ) -> Placed<'a> {
        let mut layout = self.best_layout(&Placer::new(outline, taken));
        self.add_arrows(&mut layout);
        let stops = self.stops(&mut layout);
        for &share in self.photo_shares {
            let at = self.units(self.route.at(share));
            layout.add_mark(Some(share), Picture::Photo, at, self.pen.scale);
        }
        let arriving = (0..).zip(&layout.arriving).map(|(turn, peak)| Entrant {
            turn,
            mark: self.sprite(&peak.mark.picture),
            mark_px: peak.mark.at_px,
            label: self.sprite(&peak.label.picture),
            label_px: peak.label.at_px,
        });
        let arriving = arriving.collect();
        let mut appearing = Vec::new();
        for mark in layout.marks {
            let sprite = self.sprite(&mark.picture);
            match mark.from {
                None => sprite.lay(base, mark.at_px, 1.0),
                Some(from) => appearing.push(Appearing {
                    from,
                    sprite,
                    at_px: mark.at_px,
                }),
            }
        }
        appearing.sort_by(|a, b| a.from.total_cmp(&b.from));
        Placed {
            appearing,
            stops,
            along: layout.along,
            peaks: layout.peaks,
            arriving,
        }
    }

    // When the elevation at the ends takes the room of a label that fits
    // without it, the times go on a line of their own, unless even that
    // does not help. The name of a place at an end shows only when it takes
    // no room from the labels that fit without it.
    fn best_layout(&self, placer: &Placer<'a>) -> Layout<'a> {
        let ends = self.ends();
        let unnamed = vec![None; ends.len()];
        let mut form = EndForm::Wide;
        let mut plain = self.layout(placer, &unnamed, form);
        if self.track.times.is_some() {
            let least = self.layout(placer, &unnamed, EndForm::TimesOnly);
            if !plain.keeps(&least, &unnamed) {
                let narrow = self.layout(placer, &unnamed, EndForm::Narrow);
                if narrow.keeps(&least, &unnamed) {
                    (plain, form) = (narrow, EndForm::Narrow);
                }
            }
        }
        let points: Vec<_> = ends.iter().map(|&(end, _)| self.track.line[end]).collect();
        let named = if self.settings.end_names {
            end_places(self.places, &points)
        } else {
            unnamed
        };
        // Both ends with their names, or one of them.
        let mut choices = vec![named.clone()];
        if let [start @ Some(_), finish @ Some(_)] = named[..] {
            choices.extend([vec![start, None], vec![None, finish]]);
        }
        choices
            .iter()
            .filter(|named| named.iter().any(Option::is_some))
            .find_map(|named| {
                let layout = self.layout(placer, named, form);
                layout.keeps(&plain, named).then_some(layout)
            })
            .unwrap_or(plain)
    }

    // The vertices at the ends of the route, each with what it is.
    fn ends(&self) -> Vec<(usize, &'static str)> {
        let texts = self.pen.texts;
        if self.track.is_loop() {
            return vec![(0, texts.start_and_finish)];
        }
        vec![(0, texts.start), (self.track.line.len() - 1, texts.finish)]
    }

    // All the labels with the places of `named` at the ends.
    fn layout(
        &self,
        placer: &Placer<'a>,
        named: &[Option<&'a Place>],
        form: EndForm,
    ) -> Layout<'a> {
        let mut layout = Layout {
            placer: placer.clone(),
            marks: Vec::new(),
            ends: Vec::new(),
            along: Vec::new(),
            peaks: Vec::new(),
            arriving: Vec::new(),
            background: Vec::new(),
        };
        self.add_ends(&mut layout, named, form);
        self.add_along(&mut layout, named);
        if self.settings.km_markers {
            self.add_kilometres(&mut layout);
        }
        self.add_peaks(&mut layout, named);
        if self.settings.background_names {
            self.add_background(&mut layout, named);
        }
        if self.settings.minimap && self.country.is_some() {
            self.add_minimap(&mut layout);
        }
        layout
    }

    fn add_ends(&self, layout: &mut Layout<'a>, named: &[Option<&'a Place>], form: EndForm) {
        let ends = self.ends();
        for &(end, _) in &ends {
            let at = self.vertex_at(end);
            layout.placer.take(Room::around(at, END_ROOM));
        }
        for (&(end, word), named) in ends.iter().zip(named) {
            let times = self.track.times.as_ref().map(|times| {
                let time = |seconds: f64| self.pen.clock.time(times.start_s + seconds);
                if ends.len() == 1 {
                    format!("{}–{}", time(0.0), time(times.total_s()))
                } else if end == 0 {
                    time(0.0)
                } else {
                    time(times.total_s())
                }
            });
            let elevation = (self.settings.end_elevation && form != EndForm::TimesOnly)
                .then(|| self.pen.texts.metres(self.elevation_m[end]));
            let (head, word) = match named {
                Some(place) if form != EndForm::TimesOnly => {
                    (wrapped(&place.name, LONG_NAME), Some(word.to_owned()))
                }
                _ => (vec![word.to_owned()], None),
            };
            let mut facts: Vec<String> = word.into_iter().chain(elevation).collect();
            let mut lines = Vec::new();
            if form == EndForm::Narrow {
                lines.push(facts.join(", "));
                facts.clear();
            }
            facts.extend(times);
            lines.push(facts.join(", "));
            lines.retain(|line| !line.is_empty());
            let rows = self.label_rows(head, lines);
            let at = self.vertex_at(end);
            let placed = self.add_text(layout, at, &rows, None, &[Search::WIDE]);
            layout.ends.push(placed);
        }
    }

    fn add_along(&self, layout: &mut Layout<'a>, named: &[Option<&'a Place>]) {
        let mut near: Vec<&Place> = self
            .places
            .iter()
            .filter(|place| {
                place
                    .kind
                    .reach_m()
                    .is_some_and(|reach_m| place.off_m <= reach_m)
            })
            .collect();
        near.sort_by(|a, b| {
            let by_priority = b.kind.priority().cmp(&a.kind.priority());
            by_priority.then(a.off_m.total_cmp(&b.off_m))
        });
        let mut chosen: Vec<(&Place, f64)> = Vec::new();
        for place in near {
            let share = self.route.vertex_shares[place.vertex];
            let own = place.kind == PlaceKind::Own;
            let (from_ends, from_others) = if own {
                (OWN_FROM_ENDS, OWN_FROM_OTHERS)
            } else {
                (FROM_ENDS, FROM_OTHERS)
            };
            let has_room = share > from_ends
                && share < 1.0 - from_ends
                && chosen.iter().all(|(other, at)| {
                    (share - at).abs() >= from_others && other.name != place.name
                });
            let wanted = own || chosen.len() < self.settings.places;
            if has_room && wanted && !is_named(named, place) {
                chosen.push((place, share));
            }
        }
        chosen.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (place, _) in &chosen {
            let at = self.vertex_at(place.vertex);
            layout.placer.take(Room::around(at, PLACE_ROOM));
        }
        for (place, share) in chosen {
            let elevation_m = place.elevation_m.unwrap_or(self.elevation_m[place.vertex]);
            let mut facts = self.pen.texts.metres(elevation_m);
            if let Some(times) = &self.track.times {
                let arrived_s = times.start_s + times.arrive_s[place.vertex];
                facts = format!("{facts}, {}", self.pen.clock.time(arrived_s));
            }
            let rows = self.label_rows(wrapped(&place.name, LONG_NAME), vec![facts]);
            let at = self.vertex_at(place.vertex);
            // With no free space nearby the place is left out of the film.
            if self.add_text(layout, at, &rows, Some(share), &[PLACE_SEARCH]) {
                layout.add_mark(Some(share), Picture::Place, at, self.pen.scale);
                layout.along.push((place, share));
            }
        }
    }

    fn add_kilometres(&self, layout: &mut Layout<'a>) {
        let last = self.track.line.len() - 1;
        for (kilometre, share) in kilometres(self.track, &self.route.vertex_shares) {
            let at = self.units(self.route.at(share));
            let near = |vertex: usize, reach: f64| {
                let (x, y) = self.vertex_at(vertex);
                (at.0 - x).hypot(at.1 - y) < reach
            };
            let at_place = layout
                .along
                .iter()
                .any(|(place, _)| near(place.vertex, KM_FROM_PLACE));
            if !at_place && !near(0, KM_FROM_END) && !near(last, KM_FROM_END) {
                let picture = Picture::Kilometre(kilometre);
                layout.add_mark(Some(share), picture, at, self.pen.scale);
            }
        }
    }

    // Peaks off the route, the highest first. Those the settings have no
    // room for may still come in at the end of the intro.
    fn add_peaks(&self, layout: &mut Layout<'a>, named: &[Option<&'a Place>]) {
        let mut high: Vec<(&Place, f64)> = self
            .places
            .iter()
            .filter(|place| place.kind == PlaceKind::Peak && place.off_m > PEAK_OFF_M)
            .filter_map(|place| Some((place, place.elevation_m?)))
            .collect();
        high.sort_by(|a, b| b.1.total_cmp(&a.1));
        let around = Room::new(
            ROUTE_BOX.0 - 60.0,
            ROUTE_BOX.1 - 40.0,
            ROUTE_BOX.2 + 40.0,
            ROUTE_BOX.3 + 40.0,
        );
        let for_intro = if self.settings.intro {
            self.settings.intro_peaks
        } else {
            0
        };
        let most = self.settings.peaks.max(for_intro);
        let mut peaks: Vec<(&Place, f64, (f64, f64))> = Vec::new();
        for (place, elevation_m) in high {
            let at = self.units(self.view.pixel(place.point));
            let apart = |(x, y): (f64, f64)| (at.0 - x).hypot(at.1 - y) >= PEAKS_APART;
            let is_new = layout
                .along
                .iter()
                .all(|(other, _)| other.name != place.name)
                && !is_named(named, place);
            if peaks.len() < most
                && around.holds(at)
                && is_new
                && peaks.iter().all(|(_, _, other)| apart(*other))
            {
                peaks.push((place, elevation_m, at));
            }
        }
        let take_marks = |placer: &mut Placer, peaks: &[(&Place, f64, (f64, f64))]| {
            for &(_, _, (x, y)) in peaks {
                placer.take(Room::new(x - 12.0, y - 4.0, x + 12.0, y + 22.0));
            }
        };
        let (by_route, only_arriving) = peaks.split_at(self.settings.peaks.min(peaks.len()));
        take_marks(&mut layout.placer, by_route);
        for &peak in by_route {
            // The mark of a peak is there only together with its label.
            if let Some(arriving) = self.peak(&mut layout.placer, peak) {
                let marks = [arriving.label.clone(), arriving.mark.clone()];
                layout.marks.extend(marks);
                layout.peaks.push(arriving.name);
                layout.arriving.push(arriving);
            }
        }
        // They take no room from the other labels of the route.
        let mut placer = layout.placer.clone();
        take_marks(&mut placer, only_arriving);
        for &peak in only_arriving {
            layout.arriving.extend(self.peak(&mut placer, peak));
        }
        layout
            .arriving
            .sort_by(|a, b| b.elevation_m.total_cmp(&a.elevation_m));
        layout.arriving.truncate(for_intro);
    }

    // A peak with its label, when there is room for it.
    fn peak(
        &self,
        placer: &mut Placer,
        (place, elevation_m, (x, y)): (&'a Place, f64, (f64, f64)),
    ) -> Option<Arriving<'a>> {
        let lines = wrapped(&place.name, LONG_NAME);
        let rows = peak_rows(lines, elevation_m, self.pen);
        let searches = [PEAK_SEARCH, PEAK_SIDE_SEARCH];
        let k = self.pen.scale;
        Some(Arriving {
            name: &place.name,
            elevation_m,
            label: self.text(placer, (x, y + 9.0), &rows, None, &searches)?,
            mark: Mark::around((x, y + 10.0), None, Picture::Peak, k),
        })
    }

    // Lakes and towns in smaller type.
    fn add_background(&self, layout: &mut Layout<'a>, named: &[Option<&'a Place>]) {
        let lakes = self.features.iter().filter(|feature| feature.is_water());
        let lakes = lakes.filter_map(|lake| {
            let (latitude, longitude) = lake.position_deg()?;
            let point = self.track.projection.point(latitude, longitude);
            Some((self.naming.name(lake)?, point, LAKE_NAME))
        });
        let towns = self
            .places
            .iter()
            .filter(|place| place.kind.is_settlement())
            .map(|place| (place.name.clone(), place.point, TOWN_NAME));
        for (name, point, colour) in lakes.chain(towns) {
            let at = self.units(self.view.pixel(point));
            let is_known = layout.along.iter().any(|(place, _)| place.name == name)
                || named.iter().flatten().any(|place| place.name == name)
                || layout.background.contains(&name);
            if is_known || layout.background.len() >= MOST_BACKGROUND_NAMES || !MAP.holds(at) {
                continue;
            }
            let rows: Vec<Row> = wrapped(&name, LONG_BACKGROUND_NAME)
                .into_iter()
                .map(|line| self.pen.row(line, (Face::Regular, 17.0), colour, 21.0))
                .collect();
            if self.add_text(layout, at, &rows, None, &[BACKGROUND_SEARCH]) {
                layout.background.push(name);
            }
        }
    }

    fn add_minimap(&self, layout: &mut Layout<'a>) {
        let room = MINIMAP_CORNERS
            .map(|(x, y)| Room::new(x, y, x + minimap::SIDE, y + minimap::SIDE))
            .into_iter()
            .find(|room| {
                layout.placer.is_free(&room.grown(APART)) && layout.placer.gap(room) > MINIMAP_GAP
            });
        if let Some(room) = room {
            layout.placer.take(room);
            let k = self.pen.scale;
            layout.marks.push(Mark {
                from: None,
                picture: Picture::Minimap,
                at_px: (room.left * k, room.top * k),
            });
        }
    }

    // Arrows beside the route that show which way it goes.
    fn add_arrows(&self, layout: &mut Layout<'a>) {
        for about in ARROWS {
            let mut best: Option<(f64, f64, (f64, f64), Room)> = None;
            for step in -5..=5 {
                let share = about + f64::from(step) * 0.01;
                let (from, to) = (self.route.at(share - 0.004), self.route.at(share + 0.004));
                let (across, down) = (to.0 - from.0, to.1 - from.1);
                let length = across.hypot(down);
                if length <= 0.0 {
                    continue;
                }
                let way = (across / length, down / length);
                let (x, y) = self.units((f64::midpoint(from.0, to.0), f64::midpoint(from.1, to.1)));
                let beside = (x - way.1 * ARROW_OFF, y + way.0 * ARROW_OFF);
                let room = Room::around(beside, ARROW_ROOM);
                if !layout.placer.is_free(&room.grown(ARROW_APART)) || room.left < MAP.left {
                    continue;
                }
                let gap = layout.placer.gap(&room);
                if best.as_ref().is_none_or(|(most, ..)| gap > *most) {
                    best = Some((gap, share, way, room));
                }
            }
            if let Some((_, share, way, room)) = best.filter(|(gap, ..)| *gap > ARROW_GAP) {
                let at = room.middle();
                layout.add_mark(Some(share), Picture::Arrow(way), at, self.pen.scale);
                layout.placer.take(room);
            }
        }
    }

    // The stops the film waits at, each with a place for its label.
    fn stops(&self, layout: &mut Layout<'a>) -> Vec<Stop> {
        let shortest_s = self.settings.stop_minutes * 60.0;
        let Some(times) = self.track.times.as_ref().filter(|_| shortest_s > 0.0) else {
            return Vec::new();
        };
        let k = self.pen.scale;
        let mut stops = Vec::new();
        for vertex in 1..self.track.line.len() - 1 {
            let stood_s = times.leave_s[vertex] - times.arrive_s[vertex];
            if stood_s < shortest_s {
                continue;
            }
            let texts = self.pen.texts;
            let minutes = texts.with_unit((stood_s / 60.0).round_ties_even(), 0, "min");
            let text = format!("{} {minutes}", texts.stop);
            let rows = [self.pen.row(text, (Face::Semibold, 22.0), WHITE, 28.0)];
            let label = text_sprite(&rows, k, Align::Left, self.pen.labels);
            let (x, y) = self.vertex_at(vertex);
            let size = (label.width_px / k, label.height_px / k);
            let (left, top) = match layout.placer.place((x, y), size, &STOP_SEARCH) {
                Some((room, _)) => (room.left, room.top),
                None => (x - size.0 / 2.0, y - STOP_ABOVE),
            };
            stops.push(Stop {
                vertex,
                share: self.route.vertex_shares[vertex],
                label,
                at_px: (left * k, top * k),
            });
        }
        stops
    }

    // A label for a point, where the first search that finds room puts it.
    fn add_text(
        &self,
        layout: &mut Layout<'a>,
        at: (f64, f64),
        rows: &[Row<'a>],
        from: Option<f64>,
        searches: &[Search],
    ) -> bool {
        let label = self.text(&mut layout.placer, at, rows, from, searches);
        let placed = label.is_some();
        layout.marks.extend(label);
        placed
    }

    fn text(
        &self,
        placer: &mut Placer,
        at: (f64, f64),
        rows: &[Row<'a>],
        from: Option<f64>,
        searches: &[Search],
    ) -> Option<Mark<'a>> {
        let k = self.pen.scale;
        let (width, height) = text_size_px(rows, k, self.pen.labels);
        let size = (width / k, height / k);
        let (room, align) = searches
            .iter()
            .find_map(|search| placer.place(at, size, search))?;
        Some(Mark {
            from,
            picture: Picture::Text(rows.to_vec(), align),
            at_px: (room.left * k, room.top * k),
        })
    }

    // The name of a place and what is known of it.
    fn label_rows(&self, head: Vec<String>, facts: Vec<String>) -> Vec<Row<'a>> {
        let head = head
            .into_iter()
            .map(|line| self.pen.row(line, (Face::Semibold, 26.0), WHITE, 30.0));
        let facts = facts
            .into_iter()
            .map(|line| self.pen.row(line, (Face::Regular, 20.0), MUTED, 26.0));
        head.chain(facts).collect()
    }

    fn sprite(&self, picture: &Picture) -> Sprite {
        let k = self.pen.scale;
        let side = picture.side() * k;
        let middle = side / 2.0;
        match picture {
            Picture::Text(rows, align) => text_sprite(rows, k, *align, self.pen.labels),
            Picture::Place => Sprite::drawn(side, side, |sprite| {
                disc(
                    sprite,
                    (middle, middle),
                    10.5 * k,
                    WHITE,
                    Some((3.0 * k, DARK)),
                );
            }),
            Picture::Kilometre(number) => Sprite::drawn(side, side, |sprite| {
                disc(
                    sprite,
                    (middle, middle),
                    10.0 * k,
                    WHITE,
                    Some((1.6 * k, DARK)),
                );
                let number = number.to_string();
                let size = if number.len() < 3 { 11.0 } else { 9.0 };
                let font = self.pen.fonts.semibold.at(size * k);
                font.draw_middle(sprite, &number, (middle, middle), DARK);
            }),
            Picture::Peak => peak_mark(k),
            Picture::Photo => Sprite::drawn(side, side, |sprite| {
                let mut square = |inset: f64, corner: f64, colour| {
                    let size = side - 2.0 * inset;
                    if let Some(square) = rounded((inset, inset), (size, size), corner) {
                        fill(sprite, &square, colour);
                    }
                };
                square(2.0 * k, 3.5 * k, DARK);
                square(4.4 * k, 1.1 * k, WHITE);
            }),
            Picture::Arrow((to_x, to_y)) => Sprite::drawn(side, side, |sprite| {
                // Along the route and to its side; the notch at the back
                // tells it from the mark of a peak.
                let corners = [(11.0, 0.0), (-8.0, -7.5), (-3.0, 0.0), (-8.0, 7.5)];
                let corners = corners.map(|(along, aside)| {
                    (
                        middle + (to_x * along + to_y * aside) * k,
                        middle + (to_y * along - to_x * aside) * k,
                    )
                });
                polygon(sprite, &corners, MUTED, Some((1.5 * k, DARK)));
            }),
            Picture::Minimap => Sprite::drawn(side, side, |sprite| {
                if let Some(country) = self.country {
                    minimap::draw(sprite, self.track, country, self.settings.color, k);
                }
            }),
        }
    }

    fn units(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (x / self.pen.scale, y / self.pen.scale)
    }

    fn vertex_at(&self, vertex: usize) -> (f64, f64) {
        self.units(self.route.vertices_px[vertex])
    }
}

impl<'a> Mark<'a> {
    // A square picture around a point.
    fn around((x, y): (f64, f64), from: Option<f64>, picture: Picture<'a>, scale: f64) -> Self {
        let reach = picture.side() / 2.0;
        Self {
            from,
            picture,
            at_px: ((x - reach) * scale, (y - reach) * scale),
        }
    }
}

impl Picture<'_> {
    // The side of a square picture in design units.
    fn side(&self) -> f64 {
        match self {
            Self::Text(..) => 0.0,
            Self::Place => 26.0,
            Self::Kilometre(_) => 24.0,
            Self::Peak => PEAK_SIDE,
            Self::Photo => 20.0,
            Self::Arrow(_) => 28.0,
            Self::Minimap => minimap::SIDE,
        }
    }
}

impl<'a> Layout<'a> {
    // A square picture around a point.
    fn add_mark(&mut self, from: Option<f64>, picture: Picture<'a>, at: (f64, f64), scale: f64) {
        self.marks.push(Mark::around(at, from, picture, scale));
    }

    // Whether this layout shows every label of `other` but the names that
    // are now at the ends. A name in the background may have become the
    // label of a place along the route.
    fn keeps(&self, other: &Self, named: &[Option<&Place>]) -> bool {
        let moved = |name: &str| named.iter().flatten().any(|place| place.name == name);
        let along = |name: &str| self.along.iter().any(|(place, _)| place.name == name);
        let arriving = |name: &str| self.arriving.iter().any(|peak| peak.name == name);
        let has_end = |end: usize| self.ends[end];
        let named_ends = (0..named.len()).filter(|&end| named[end].is_some());
        let other_ends = (0..other.ends.len()).filter(|&end| other.ends[end]);
        named_ends.chain(other_ends).all(has_end)
            && other
                .along
                .iter()
                .all(|(place, _)| moved(&place.name) || along(&place.name))
            && other
                .peaks
                .iter()
                .all(|name| moved(name) || self.peaks.contains(name))
            && other
                .arriving
                .iter()
                .all(|peak| moved(peak.name) || arriving(peak.name))
            && other
                .background
                .iter()
                .all(|name| moved(name) || self.background.contains(name) || along(name))
    }
}

// Whether a place already names an end of the route.
fn is_named(named: &[Option<&Place>], place: &Place) -> bool {
    named.iter().flatten().any(|end| end.name == place.name)
}

// The kilometres to mark, at most 15 of them, and the share of the route
// each lies at.
fn kilometres(track: &Track, vertex_shares: &[f64]) -> Vec<(u32, f64)> {
    const MOST: f64 = 15.0;
    const STEPS_KM: [f64; 9] = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 1000.0];
    let length_km = track.distance_m() / 1000.0;
    let step_km = STEPS_KM
        .into_iter()
        .find(|step_km| length_km / step_km <= MOST)
        .unwrap_or_else(|| 1000.0 * (length_km / 1000.0 / MOST).ceil());
    (1..)
        .map(|step| f64::from(step) * step_km)
        .take_while(|km| *km <= length_km)
        .map(|km| {
            let share = crate::numbers::interpolate(km * 1000.0, &track.shown_m, vertex_shares);
            (km as u32, share)
        })
        .collect()
}

// A name on one line, or a long one on two, each cut when it is still too
// long.
pub(super) fn wrapped(name: &str, long: usize) -> Vec<String> {
    let halves = halves(name);
    if length(name) <= long || halves.len() < 2 {
        return vec![name.to_owned()];
    }
    let cut = |line: String| {
        if length(&line) <= long + 4 {
            return line;
        }
        let start: String = line.chars().take(long + 3).collect();
        format!("{}…", start.trim_end())
    };
    halves.into_iter().map(cut).collect()
}

// A name of several words on two lines as close in length as they can be.
pub(super) fn halves(name: &str) -> Vec<String> {
    let words: Vec<&str> = name.split_whitespace().collect();
    (1..words.len())
        .map(|at| vec![words[..at].join(" "), words[at..].join(" ")])
        .min_by_key(|halves| halves.iter().map(|half| length(half)).max())
        .unwrap_or_else(|| vec![name.to_owned()])
}

fn length(text: &str) -> usize {
    text.chars().count()
}

// The label of a peak: its name and its elevation.
pub(super) fn peak_rows(name: Vec<String>, elevation_m: f64, pen: &Pen) -> Vec<Row<'_>> {
    let mut rows: Vec<Row> = name
        .into_iter()
        .map(|line| pen.row(line, (Face::Semibold, 20.0), WHITE, 24.0))
        .collect();
    let elevation = pen.texts.number(elevation_m.round_ties_even(), 0);
    rows.push(pen.row(elevation, (Face::Regular, 20.0), MUTED, 24.0));
    rows
}

// A triangle, a little lower than the middle of its picture.
pub(super) fn peak_mark(scale: f64) -> Sprite {
    Sprite::drawn(PEAK_SIDE * scale, PEAK_SIDE * scale, |sprite| {
        let corners = [(12.0, 2.0), (22.0, 21.0), (2.0, 21.0)];
        let corners = corners.map(|(x, y)| (x * scale, y * scale));
        polygon(sprite, &corners, WHITE, Some((2.2 * scale, DARK)));
    })
}

#[cfg(test)]
mod tests {
    use super::wrapped;

    #[test]
    fn a_long_name_takes_two_lines() {
        assert_eq!(wrapped("Rifugio Auronzo", 19), ["Rifugio Auronzo"]);
        assert_eq!(
            wrapped("Dreizinnenhütte Rifugio Locatelli", 19),
            ["Dreizinnenhütte", "Rifugio Locatelli"]
        );
        assert_eq!(
            wrapped("Donaudampfschifffahrt", 19),
            ["Donaudampfschifffahrt"]
        );
        assert_eq!(
            wrapped("Schronisko Przemysłowo-Handlowo-Turystyczne", 19),
            ["Schronisko", "Przemysłowo-Handlowo-T…"]
        );
    }
}
