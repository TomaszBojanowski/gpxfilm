// SPDX-License-Identifier: GPL-3.0-or-later

// The pause of the intro over the region of the route: where the camera
// stops, and the main places and the highest peaks it shows there.

use super::Entrant;
use super::camera::Camera;
use crate::map::{Feature, peaks, settlements};
use crate::places::Naming;
use crate::projection::MapPoint;
use crate::scene::labels::{LONG_NAME, PEAK_SIDE, halves, peak_mark, peak_rows, wrapped};
use crate::scene::pen::{Face, Pen};
use crate::scene::placer::Room;
use crate::sprite::{Align, DARK, Row, Sprite, WHITE, disc, text_size_px, text_sprite};
use crate::{Error, Job, Network, Settings};

// The camera stops at the closest view in which the whole region lies in
// this part of the frame. It is looked for in this many steps of the way.
const REGION_FITS: Room = Room {
    left: 60.0,
    top: 70.0,
    right: 1860.0,
    bottom: 1000.0,
};
const STEPS: u32 = 2000;
// That view must be this much larger than that of the country, and smaller
// than that of the route, to be worth a stop.
const LEAST_FROM_COUNTRY: f64 = 1.2;
const MOST_OF_ROUTE: f64 = 0.8;

// What is shown lies within this part of the frame; the label of a peak
// with the room around it may reach a little farther.
const FRAME: Room = Room {
    left: 26.0,
    top: 20.0,
    right: 1894.0,
    bottom: 1060.0,
};
const PEAK_LABEL_FRAME: Room = Room {
    left: 20.0,
    right: 1900.0,
    ..FRAME
};
// The mark of the start, and that of a place with its radius and outline.
const START_ROOM: f64 = 30.0;
const PLACE_ROOM: f64 = 7.0;
const PLACE_SIDE: f64 = 14.0;
const PLACE_RADIUS: f64 = 5.5;
const PLACE_OUTLINE: f64 = 2.0;
// Between a place with its name and anything else.
const PLACE_GAP: f64 = 14.0;
// How far from its place a name may stand, the nearer one first.
const NAME_DISTANCES: [f64; 2] = [12.0, 26.0];

// The main places by their class, the most important one first.
const CLASSES: [&str; 3] = ["city", "town", "village"];
const HIGHEST_M: f64 = 9000.0;

pub(in crate::scene) struct Region {
    // Where on its way the camera stops, from 0 to 1.
    pub(super) way: f64,
    pub(super) entrants: Vec<Entrant>,
}

impl Region {
    // None when there is nothing to stop for.
    pub(super) fn find(
        camera: &Camera,
        title: Room,
        naming: &Naming,
        settings: &Settings,
        pen: &Pen,
        (network, job): (&Network, &Job),
    ) -> Result<Option<Self>, Error> {
        let radius_m = settings.intro_radius_km * 1000.0;
        let Some(way) = stop(camera, radius_m, pen.scale).filter(|_| settings.map_features) else {
            return Ok(None);
        };
        let view = camera.view(way);
        let start = view.projection.position_deg(camera.start);
        let units = |point: MapPoint| {
            let (x, y) = view.pixel(point);
            (x / pen.scale, y / pen.scale)
        };
        // The places within the radius with the names the film shows.
        let near = |found: Option<Vec<Feature>>| {
            let found = found.unwrap_or_default().into_iter();
            found.filter_map(|feature| {
                let (latitude, longitude) = feature.position_deg()?;
                let point = view.projection.point(latitude, longitude);
                let off_m = point.distance_m(camera.start);
                let name = naming.shown_name(&feature)?;
                (off_m <= radius_m).then_some((feature, name, units(point), off_m))
            })
        };
        let mut high = Vec::new();
        if settings.intro_peaks > 0 {
            let found = peaks(start, radius_m as u32, network, job)?;
            high.extend(near(found).filter_map(|(peak, name, at, _)| {
                let elevation_m = peak.elevation_m()?;
                let sensible = elevation_m > 0.0 && elevation_m < HIGHEST_M;
                sensible.then_some((elevation_m, name, at))
            }));
            high.sort_by(|a, b| b.0.total_cmp(&a.0));
        }
        let mut main = Vec::new();
        if settings.intro_places > 0 {
            let found = settlements(start, radius_m as u32, network, job)?;
            main.extend(near(found).filter_map(|(place, name, at, off_m)| {
                let rank = (rank(&place)?, off_m);
                Some((rank, name, at))
            }));
            main.sort_by(|((a, a_off), ..), ((b, b_off), ..)| {
                a.cmp(b).then(a_off.total_cmp(b_off))
            });
        }
        let mut plan = Plan::new(title, units(camera.start), pen);
        let main: Vec<Town> = main.into_iter().map(|(_, name, at)| (name, at)).collect();
        plan.lay_out(&main, settings.intro_places, &high, settings.intro_peaks);
        let entrants = plan.entrants();
        Ok((!entrants.is_empty()).then_some(Self { way, entrants }))
    }

    pub(super) fn turns(&self) -> u32 {
        self.entrants.last().map_or(0, |last| last.turn + 1)
    }
}

// Where on its way the camera stops over the land within a radius of the
// start; None when that view is too near to either end of the way.
fn stop(camera: &Camera, radius_m: f64, scale: f64) -> Option<f64> {
    let way = (0..=STEPS)
        .rev()
        .map(|step| f64::from(step) / f64::from(STEPS))
        .find(|&way| {
            let view = camera.view(way);
            let (x, y) = view.pixel(camera.start);
            let radius = radius_m * view.pixels_per_m / scale;
            REGION_FITS.contains(&Room::around((x / scale, y / scale), radius))
        })?;
    let zoom = camera.zoom(&camera.view(way));
    let most = camera.zoom(&camera.route) * MOST_OF_ROUTE;
    (LEAST_FROM_COUNTRY < zoom && zoom < most).then_some(way)
}

// What makes a place come first: its class, and then the people in it;
// those without a number of people come last in their class.
fn rank(place: &Feature) -> Option<(usize, i64)> {
    let class = place.tag("place")?;
    let class = CLASSES.iter().position(|known| *known == class)?;
    let people = place.tag("population").and_then(population);
    Some((class, people.map_or(1, |people| -people)))
}

// How many people live in a place, as the map has it: "5794", "5 794",
// "ca. 5,800" or "5794;5800".
fn population(text: &str) -> Option<i64> {
    const BETWEEN_THOUSANDS: [char; 8] = [
        ' ', ',', '.', '\'', '\u{2019}', '\u{a0}', '\u{2009}', '\u{202f}',
    ];
    let start = text.find(|letter: char| letter.is_ascii_digit())?;
    let is_digit = |letter: char| letter.is_ascii_digit();
    let end = |text: &str| text.find(|letter| !is_digit(letter)).unwrap_or(text.len());
    let (first, mut rest) = text[start..].split_at(end(&text[start..]));
    let mut number = first.to_owned();
    while first.len() <= 3 {
        let Some(next) = rest.strip_prefix(BETWEEN_THOUSANDS) else {
            break;
        };
        if end(next) != 3 {
            break;
        }
        number += &next[..3];
        rest = &next[3..];
    }
    number.parse().ok()
}

// Names with their places in the frame; everything here is in design units.
type Town = (String, (f64, f64));
type Peak = (f64, String, (f64, f64));

// What is shown over the region and the room it takes.
struct Plan<'a> {
    pen: &'a Pen,
    title: Room,
    taken: Vec<Room>,
    places: Vec<Shown<'a>>,
    peaks: Vec<Shown<'a>>,
}

// A place or a peak with the top left corner of its label.
struct Shown<'a> {
    at: (f64, f64),
    rows: Vec<Row<'a>>,
    align: Align,
    label_at: (f64, f64),
}

impl<'a> Plan<'a> {
    fn new(title: Room, start: (f64, f64), pen: &'a Pen) -> Self {
        Self {
            pen,
            title,
            taken: vec![title, Room::around(start, START_ROOM)],
            places: Vec::new(),
            peaks: Vec::new(),
        }
    }

    // First the most important place, whose room is kept, then the peaks
    // from the highest, and then the other places where there is room.
    fn lay_out(&mut self, towns: &[Town], most_towns: usize, peaks: &[Peak], most_peaks: usize) {
        let marks: Vec<Room> = peaks
            .iter()
            .take(most_peaks)
            .map(|(_, _, at)| peak_room(*at))
            .collect();
        let mut others = towns;
        if let Some((first, rest)) = towns.split_first()
            && self.add_main_town(first, &marks)
        {
            others = rest;
        }
        for (rank, peak) in peaks.iter().enumerate() {
            if self.peaks.len() < most_peaks {
                self.add_peak(peak, rank == 0);
            }
        }
        for town in others {
            if self.places.len() < most_towns {
                self.add_town(town);
            }
        }
    }

    // The place and its name, on one line or on two, where it covers the
    // least: nothing at all if it can, then with the most room around it.
    fn add_main_town(&mut self, (name, at): &Town, peaks: &[Room]) -> bool {
        let mark = Room::around(*at, PLACE_ROOM);
        if !is_in(&FRAME, &mark) || mark.overlap(&self.title) > 0.0 {
            return false;
        }
        let one_line = (name.chars().count() <= LONG_NAME).then(|| vec![name.clone()]);
        let in_halves = halves(name);
        let mut best: Option<(_, Shown, Room)> = None;
        for lines in one_line.into_iter().chain([in_halves]) {
            let count = lines.len();
            let rows = self.name_rows(lines);
            let size = self.size(&rows);
            for distance in NAME_DISTANCES {
                for (room, align) in beside(*at, size, distance) {
                    let all = |room: &Room, others: &[Room]| -> f64 {
                        others.iter().map(|other| room.overlap(other)).sum()
                    };
                    let wide = room.grown(PLACE_GAP);
                    let near = peaks.iter().filter(|peak| wide.overlap(peak) > 0.0).count();
                    let cost = (
                        !is_in(&FRAME, &room),
                        all(&room, &self.taken) + all(&room, peaks),
                        all(&wide, &self.taken),
                        near,
                        count,
                    );
                    if best.as_ref().is_none_or(|(least, ..)| cost < *least) {
                        let shown = Shown {
                            at: *at,
                            rows: rows.clone(),
                            align,
                            label_at: (room.left, room.top),
                        };
                        best = Some((cost, shown, room));
                    }
                }
            }
        }
        let Some((_, shown, room)) = best.filter(|(cost, ..)| !cost.0) else {
            return false;
        };
        self.taken.extend([mark, room]);
        self.places.push(shown);
        true
    }

    // A peak with its label above it, below it, on its right or on its
    // left, the first one that is free. The highest one is shown anyway.
    fn add_peak(&mut self, (elevation_m, name, at): &Peak, is_highest: bool) {
        let mark = peak_room(*at);
        let sure = is_highest && is_in(&FRAME, &mark) && mark.overlap(&self.title) <= 0.0;
        if !self.is_free(&mark) && !sure {
            return;
        }
        let rows = peak_rows(wrapped(name, LONG_NAME), *elevation_m, self.pen);
        let (width, height) = self.size(&rows);
        let (x, y) = *at;
        // Above and below a mark near the edge it stays in the frame.
        let left = (x - width / 2.0).min(FRAME.right - width).max(FRAME.left);
        let spots = [
            (left, y - 8.0 - height),
            (left, y + 26.0),
            (x + 20.0, y + 10.0 - height / 2.0),
            (x - 20.0 - width, y + 10.0 - height / 2.0),
        ];
        let covered =
            |room: &Room| -> f64 { self.taken.iter().map(|taken| room.overlap(taken)).sum() };
        let spot = spots
            .into_iter()
            .map(|(left, top)| {
                let right = left + width;
                let room = Room::new(left - 6.0, top - 4.0, right + 6.0, top + height + 4.0);
                (covered(&room), room, (left, top))
            })
            .filter(|(_, room, _)| is_in(&PEAK_LABEL_FRAME, room))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|(covered, ..)| sure || *covered <= 0.0);
        if let Some((_, room, label_at)) = spot {
            self.taken.extend([mark, room]);
            self.peaks.push(Shown {
                at: *at,
                rows,
                align: Align::Centre,
                label_at,
            });
        }
    }

    fn add_town(&mut self, (name, at): &Town) {
        let mark = Room::around(*at, PLACE_ROOM);
        let is_free = |room: &Room| self.is_free(&room.grown(PLACE_GAP));
        if !is_free(&mark) {
            return;
        }
        let rows = self.name_rows(wrapped(name, LONG_NAME));
        let spot = beside(*at, self.size(&rows), NAME_DISTANCES[0])
            .into_iter()
            .find(|(room, _)| is_in(&FRAME, room) && is_free(room));
        if let Some((room, align)) = spot {
            self.taken.extend([mark, room]);
            self.places.push(Shown {
                at: *at,
                rows,
                align,
                label_at: (room.left, room.top),
            });
        }
    }

    fn is_free(&self, room: &Room) -> bool {
        self.taken.iter().all(|taken| room.overlap(taken) <= 0.0)
    }

    fn name_rows(&self, lines: Vec<String>) -> Vec<Row<'a>> {
        let row = |line| self.pen.row(line, (Face::Semibold, 20.0), WHITE, 24.0);
        lines.into_iter().map(row).collect()
    }

    fn size(&self, rows: &[Row]) -> (f64, f64) {
        let k = self.pen.scale;
        let (width, height) = text_size_px(rows, k, self.pen.labels);
        (width / k, height / k)
    }

    // The places come in together, and then the peaks one by one.
    fn entrants(&self) -> Vec<Entrant> {
        let k = self.pen.scale;
        let first_peak = u32::from(!self.places.is_empty());
        let entrant = |turn, shown: &Shown, mark: Sprite, (left, top): (f64, f64)| Entrant {
            turn,
            mark,
            mark_px: ((shown.at.0 - left) * k, (shown.at.1 - top) * k),
            label: text_sprite(&shown.rows, k, shown.align, self.pen.labels),
            label_px: (shown.label_at.0 * k, shown.label_at.1 * k),
        };
        let place_mark = || {
            Sprite::drawn(PLACE_SIDE * k, PLACE_SIDE * k, |sprite| {
                let middle = PLACE_SIDE / 2.0 * k;
                let outline = Some((PLACE_OUTLINE * k, DARK));
                disc(sprite, (middle, middle), PLACE_RADIUS * k, WHITE, outline);
            })
        };
        let places = self.places.iter().map(|place| {
            let middle = PLACE_SIDE / 2.0;
            entrant(0, place, place_mark(), (middle, middle))
        });
        let peaks = (first_peak..)
            .zip(&self.peaks)
            .map(|(turn, peak)| entrant(turn, peak, peak_mark(k), (PEAK_SIDE / 2.0, 2.0)));
        places.chain(peaks).collect()
    }
}

// Whether a room lies inside a part of the frame and does not touch its
// edges.
fn is_in(part: &Room, room: &Room) -> bool {
    part.holds((room.left, room.top)) && part.holds((room.right, room.bottom))
}

// The mark of a peak with a little room around it.
fn peak_room((x, y): (f64, f64)) -> Room {
    Room::new(x - 16.0, y - 6.0, x + 16.0, y + 26.0)
}

// Where a label may stand at a distance from a point: on its right, on its
// left, above it, below it, and then aslant.
fn beside((x, y): (f64, f64), (width, height): (f64, f64), distance: f64) -> [(Room, Align); 8] {
    let aslant = distance * 0.7;
    let (middle_left, middle_top) = (x - width / 2.0, y - height / 2.0);
    [
        (x + distance, middle_top, Align::Left),
        (x - distance - width, middle_top, Align::Right),
        (middle_left, y - distance - height, Align::Centre),
        (middle_left, y + distance, Align::Centre),
        (x + aslant, y - aslant - height, Align::Left),
        (x + aslant, y + aslant, Align::Left),
        (x - aslant - width, y - aslant - height, Align::Right),
        (x - aslant - width, y + aslant, Align::Right),
    ]
    .map(|(left, top, align)| (Room::new(left, top, left + width, top + height), align))
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "a panic is how a test fails")]
mod tests {
    use super::{Peak, Plan, Room, Shown, Town, population, rank};
    use crate::map::Feature;
    use crate::scene::pen::Pen;
    use crate::{FrameSize, Settings};

    const START: (f64, f64) = (1200.0, 500.0);

    fn town(name: &str, x: f64, y: f64) -> Town {
        (name.into(), (x, y))
    }

    fn peak(elevation_m: f64, name: &str, x: f64, y: f64) -> Peak {
        (elevation_m, name.into(), (x, y))
    }

    // What is shown of at most four places and five peaks: for each its name
    // and where its label is from its mark.
    fn shown(towns: &[Town], peaks: &[Peak]) -> [Vec<(String, &'static str)>; 2] {
        let size = FrameSize {
            width: 1920,
            height: 1080,
        };
        let settings = Settings {
            size,
            ..Settings::default()
        };
        let pen = Pen::new(&settings).unwrap();
        let mut plan = Plan::new(Room::new(0.0, 0.0, 546.0, 380.0), START, &pen);
        plan.lay_out(towns, 4, peaks, 5);
        let side = |shown: &Shown| {
            let (width, height) = plan.size(&shown.rows);
            let (left, top) = shown.label_at;
            let (x, y) = shown.at;
            if top + height <= y {
                "above"
            } else if top >= y {
                "below"
            } else if left >= x {
                "right"
            } else {
                assert!(left + width <= x);
                "left"
            }
        };
        [&plan.places, &plan.peaks].map(|all| {
            all.iter()
                .map(|one| (one.rows[0].text.clone(), side(one)))
                .collect()
        })
    }

    fn names<'a>(shown: &'a [(String, &'static str)]) -> Vec<&'a str> {
        shown.iter().map(|(name, _)| name.as_str()).collect()
    }

    #[test]
    fn the_label_of_a_peak_goes_above_below_right_and_left() {
        let antelao = [peak(3264.0, "Antelao", 1000.0, 600.0)];
        let around = |towns: &[Town]| shown(towns, &antelao)[1][0].1;
        assert_eq!(around(&[]), "above");
        // A place above it sends it below.
        assert_eq!(around(&[town("A", 1000.0, 560.0)]), "below");
        // Between the start above it and a place below it: to the right.
        let by_start = [peak(3264.0, "Antelao", 1200.0, 560.0)];
        let shown = shown(&[town("A", 1200.0, 620.0)], &by_start);
        assert_eq!(shown[1][0].1, "right");
    }

    #[test]
    fn only_the_highest_peak_is_shown_without_room() {
        let free = peak(3100.0, "Free", 1600.0, 900.0);
        let by_start = |name| peak(3200.0, name, START.0, START.1 - 30.0);
        let [_, shown_peaks] = shown(&[], &[by_start("High"), by_start("Low"), free.clone()]);
        assert_eq!(names(&shown_peaks), ["High", "Free"]);
        // Under the title it is not shown, and the next one is not sure to
        // be shown in its place.
        let under_title = peak(3264.0, "Title", 300.0, 200.0);
        let [_, shown_peaks] = shown(&[], &[under_title, by_start("Low"), free]);
        assert_eq!(names(&shown_peaks), ["Free"]);
    }

    #[test]
    fn the_main_place_keeps_its_room_and_the_others_take_what_is_left() {
        let towns = [
            town("Main", 900.0, 700.0),
            town("Too near", 905.0, 712.0),
            town("On the start", 1210.0, 505.0),
            town("Under the title", 300.0, 150.0),
            town("Second", 1500.0, 800.0),
            town("Third", 1600.0, 300.0),
            town("Fourth", 1700.0, 950.0),
            town("Fifth", 1100.0, 950.0),
        ];
        // The label of the peak goes out of the way of the main place.
        let [places, peaks] = shown(&towns, &[peak(3264.0, "Antelao", 900.0, 750.0)]);
        assert_eq!(names(&places), ["Main", "Second", "Third", "Fourth"]);
        assert_eq!(peaks, [("Antelao".to_owned(), "below")]);
        // A main place under the title is not shown, and the others are.
        let [places, _] = shown(&towns[3..5], &[]);
        assert_eq!(names(&places), ["Second"]);
    }

    #[test]
    fn the_name_of_the_main_place_covers_no_peak_and_is_never_cut() {
        let name = "Le Bourg-d'Oisans";
        let beside = |x: f64| {
            let peaks = [peak(3264.0, "Peak", x - 60.0, 520.0)];
            shown(&[town(name, x, 520.0)], &peaks)[0].clone()
        };
        assert_eq!(beside(1600.0), [(name.to_owned(), "right")]);
        // No room on the right, and a peak on the left.
        assert_eq!(beside(1790.0), [(name.to_owned(), "above")]);
        let long = [
            town("Dreizinnenhütte-Rifugio-Locatelli Sexten", 1000.0, 600.0),
            town("Auronzohütte-Rifugio-Auronzo Misurina", 1000.0, 800.0),
        ];
        assert_eq!(
            names(&shown(&long, &[])[0]),
            [
                "Dreizinnenhütte-Rifugio-Locatelli",
                "Auronzohütte-Rifugio-A…"
            ]
        );
        // Peaks on both sides of another place: its name goes above it.
        let towns = [town("First", 1000.0, 600.0), town("Second", 1000.0, 700.0)];
        let peaks = [
            peak(3264.0, "East", 1090.0, 700.0),
            peak(3200.0, "West", 910.0, 700.0),
        ];
        assert_eq!(shown(&towns, &peaks)[0][1], ("Second".to_owned(), "above"));
    }

    #[test]
    fn a_city_comes_before_a_town_and_more_people_before_fewer() {
        let rank = |class: &str, people: &str| {
            let tags = serde_json::json!({ "place": class, "population": people });
            let place = serde_json::json!({ "tags": tags });
            rank(&serde_json::from_value::<Feature>(place).unwrap())
        };
        let ordered = [
            rank("city", "5000"),
            rank("town", "9000"),
            rank("town", "800"),
            rank("town", "unknown"),
            rank("village", "20000"),
        ];
        assert!(ordered.iter().all(Option::is_some) && ordered.is_sorted());
        assert_eq!(rank("hamlet", "50"), None);
    }

    #[test]
    fn the_number_of_people_is_read_as_people_write_it() {
        for (text, people) in [
            ("5794", Some(5794)),
            ("5 794", Some(5794)),
            ("5,794", Some(5794)),
            ("1.234.567", Some(1_234_567)),
            ("ca. 5800", Some(5800)),
            ("5794;5800", Some(5794)),
            ("3\u{a0}270", Some(3270)),
            ("12", Some(12)),
            ("12, 2019", Some(12)),
            ("", None),
            ("unknown", None),
        ] {
            assert_eq!(population(text), people, "{text}");
        }
    }
}
