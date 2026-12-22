// SPDX-License-Identifier: GPL-3.0-or-later

// The maps the camera flies through, each half the scale of the one before
// and one more for its stop over the region, and the picture of any moment
// of the flight made from them.

use rayon::prelude::*;
use tiny_skia::{Pixmap, PremultipliedColorU8};

use super::camera::Camera;
use crate::map::{Country, Highlighted, countries, margin_px, overview, scrim};
use crate::projection::MapPoint;
use crate::scene::pen::{Face, Pen};
use crate::sprite::Rgba;
use crate::timeline::smooth;
use crate::view::View;
use crate::{Error, Job, Network, Settings, Stage};

// The country stands out less on each closer map, and not at all on one
// this many doublings of the scale closer.
const COUNTRY_FADES_DOUBLINGS: f64 = 4.0;
// The next closer map comes in while the scale grows by this many doublings.
const COME_IN_DOUBLINGS: f64 = 0.35;
// A map a hair smaller than the frame still covers it.
const COVERS: f64 = 0.999;

// In design units.
const NAME_SIZE: f64 = 58.0;
const NAME_HEIGHT: f64 = 62.0;
const NAME_COLOUR: Rgba = [255, 255, 255, 235];
const NAME_LEFT: f64 = 700.0;
const NAME_RIGHT: f64 = 1856.0;
// The name moves this far from the start when it would lie on it.
const NAME_NEAR_START: f64 = 150.0;
const NAME_OFF_START: f64 = 170.0;
const FRAME_MIDDLE: f64 = 540.0;

struct Level {
    view: View,
    map: Pixmap,
}

pub(super) struct Levels {
    // The closest one first.
    levels: Vec<Level>,
    // How bright each pixel of a frame is.
    light: Vec<f32>,
}

impl Levels {
    // `wide` is the map of the route with a margin around the frame, and
    // `stop` where on its way the camera stops.
    pub(super) fn draw(
        (camera, stop): (&Camera, Option<f64>),
        wide: (Pixmap, View),
        country: Option<&Country>,
        sun_deg: (f64, f64),
        settings: &Settings,
        network: &Network,
        job: &Job,
    ) -> Result<Self, Error> {
        let (route, projection) = (&camera.route, camera.route.projection);
        let highlighted = Highlighted {
            borders: countries()
                .iter()
                .flat_map(|country| country.rings(projection))
                .collect(),
            country: country.map_or_else(Vec::new, |country| country.main_rings(projection)),
        };
        // Those between the route and the country.
        let between = (camera.zoom(route).log2().ceil() as u32).saturating_sub(1);
        let mut views: Vec<View> = (1..=between)
            .map(|step| {
                let scale = route.pixels_per_m / f64::from(step).exp2();
                View::around(route.middle(), scale, projection, route.size)
            })
            .collect();
        views.push(camera.country);
        // The camera stands still over this one, so it must be sharp; its
        // margin lets it come in whole before the camera stops.
        let stop = stop.map(|way| camera.view(way).with_margin(margin_px(route.size)));
        views.extend(stop);
        views.sort_by(|a, b| b.pixels_per_m.total_cmp(&a.pixels_per_m));
        let mut levels = vec![Level {
            map: wide.0,
            view: wide.1,
        }];
        for (done, view) in views.iter().enumerate() {
            job.progress(Stage::Intro, done as u32, views.len() as u32);
            let doublings = camera.zoom(view).log2();
            let strength = (1.0 - doublings / COUNTRY_FADES_DOUBLINGS).clamp(0.0, 1.0);
            let shown = (&highlighted, strength);
            let map = overview(view, shown, sun_deg, settings.map_style, network, job)?;
            levels.push(Level { view: *view, map });
        }
        Ok(Self {
            levels,
            light: scrim(route.size),
        })
    }

    // Writes the name of the country on the map of it, away from the start
    // of the route.
    pub(super) fn name_country(&mut self, name: &str, at: MapPoint, start: MapPoint, pen: &Pen) {
        let k = pen.scale;
        let Level { view, map } = self.levels.last_mut().expect("the country has a map");
        let units = |point: MapPoint| {
            let (x, y) = view.pixel(point);
            (x / k, y / k)
        };
        let (x, y) = off_start(units(at), units(start));
        let name = pen.text(&[pen.row(name, (Face::Display, NAME_SIZE), NAME_COLOUR, NAME_HEIGHT)]);
        let left = (x * k - name.width_px / 2.0)
            .min(NAME_RIGHT * k - name.width_px)
            .max(NAME_LEFT * k);
        name.lay(map, (left, y * k - name.height_px / 2.0), 1.0);
    }

    // The map as the camera sees it, with its darkness under the texts.
    pub(super) fn seen(&self, view: &View) -> Pixmap {
        let last = self.levels.len() - 1;
        let at = (0..last)
            .find(|&at| self.levels[at].covers(view) >= COVERS)
            .unwrap_or(last);
        let level = &self.levels[at];
        let closer = Sampled::new(level, view);
        // Until it has come in whole, the farther map shows under it.
        let farther = self.levels.get(at + 1).and_then(|farther| {
            let doublings = level.covers(view).max(1.0).log2();
            let come = smooth((doublings / COME_IN_DOUBLINGS).min(1.0)) as f32;
            (come < 1.0).then(|| (Sampled::new(farther, view), come))
        });
        let width = view.size.width as usize;
        let mut frame = Pixmap::new(view.size.width, view.size.height)
            .expect("Settings::check refuses a frame with a zero side");
        frame
            .pixels_mut()
            .par_chunks_exact_mut(width)
            .zip(self.light.par_chunks_exact(width))
            .enumerate()
            .for_each(|(y, (line, light))| {
                let closer = closer.line(y);
                let farther = farther.as_ref().map(|(map, come)| (map.line(y), come));
                for (x, (pixel, light)) in line.iter_mut().zip(light).enumerate() {
                    let mut colour = closer.at(x);
                    if let Some((farther, come)) = &farther {
                        let under = farther.at(x);
                        colour =
                            std::array::from_fn(|of| under[of] + (colour[of] - under[of]) * *come);
                    }
                    let [red, green, blue] = colour.map(|value| (value * light + 0.5) as u8);
                    *pixel = PremultipliedColorU8::from_rgba(red, green, blue, u8::MAX)
                        .expect("an opaque colour is valid");
                }
            });
        frame
    }
}

// A place for a name that does not lie on the start of the route: below a
// start in the upper half of the frame, above one in the lower half.
fn off_start((x, y): (f64, f64), (start_x, start_y): (f64, f64)) -> (f64, f64) {
    if (x - start_x).hypot(y - start_y) >= NAME_NEAR_START {
        (x, y)
    } else if start_y < FRAME_MIDDLE {
        (x, start_y + NAME_OFF_START)
    } else {
        (x, start_y - NAME_OFF_START)
    }
}

impl Level {
    // How many times larger the map is than the part of it in a view.
    fn covers(&self, view: &View) -> f64 {
        let ratio = self.view.pixels_per_m / view.pixels_per_m;
        let (x, y) = self.view.pixel(view.middle());
        let covers = |middle: f64, side: u32, seen: u32| {
            let half = f64::from(side) / 2.0;
            half / ((middle - half).abs() + f64::from(seen) / 2.0 * ratio)
        };
        let across = covers(x, self.view.size.width, view.size.width);
        across.min(covers(y, self.view.size.height, view.size.height))
    }
}

// A map read between its pixels at those of a view.
struct Sampled<'a> {
    map: &'a Pixmap,
    // For each column and row of the view the first of the two pixels of
    // the map around it, and how near the other one is.
    columns: Vec<(usize, f32)>,
    rows: Vec<(usize, f32)>,
}

struct SampledLine<'a> {
    above: &'a [PremultipliedColorU8],
    below: &'a [PremultipliedColorU8],
    down: f32,
    columns: &'a [(usize, f32)],
}

impl<'a> Sampled<'a> {
    fn new(level: &'a Level, view: &View) -> Self {
        let ratio = level.view.pixels_per_m / view.pixels_per_m;
        let (left, top) = level.view.pixel(view.point(0.0, 0.0));
        let places = |start: f64, seen: u32, side: u32| -> Vec<(usize, f32)> {
            (0..seen)
                .map(|at| {
                    let place = start + (f64::from(at) + 0.5) * ratio - 0.5;
                    let place = place.clamp(0.0, f64::from(side - 1));
                    let first = (place as usize).min(side as usize - 2);
                    (first, (place - first as f64) as f32)
                })
                .collect()
        };
        Self {
            map: &level.map,
            columns: places(left, view.size.width, level.view.size.width),
            rows: places(top, view.size.height, level.view.size.height),
        }
    }

    fn line(&self, y: usize) -> SampledLine<'_> {
        let width = self.map.width() as usize;
        let (first, down) = self.rows[y];
        let line = |row: usize| &self.map.pixels()[row * width..(row + 1) * width];
        SampledLine {
            above: line(first),
            below: line(first + 1),
            down,
            columns: &self.columns,
        }
    }
}

impl SampledLine<'_> {
    // Red, green and blue from 0 to 255.
    fn at(&self, x: usize) -> [f32; 3] {
        let (first, right) = self.columns[x];
        let colour =
            |pixel: PremultipliedColorU8| [pixel.red(), pixel.green(), pixel.blue()].map(f32::from);
        let between = |line: &[PremultipliedColorU8]| {
            let (left, next) = (colour(line[first]), colour(line[first + 1]));
            std::array::from_fn::<f32, 3, _>(|of| left[of] + (next[of] - left[of]) * right)
        };
        let (above, below) = (between(self.above), between(self.below));
        std::array::from_fn(|of| above[of] + (below[of] - above[of]) * self.down)
    }
}

#[cfg(test)]
mod tests {
    use super::off_start;

    #[test]
    fn the_name_of_the_country_keeps_away_from_the_start() {
        let name = (1300.0, 400.0);
        assert_eq!(off_start(name, (1300.0, 560.0)), name);
        assert_eq!(off_start(name, (1200.0, 450.0)), (1300.0, 620.0));
        let low = (1300.0, 700.0);
        assert_eq!(off_start(low, (1250.0, 600.0)), (1300.0, 430.0));
    }
}
