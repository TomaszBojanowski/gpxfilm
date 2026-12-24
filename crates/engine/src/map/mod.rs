// SPDX-License-Identifier: GPL-3.0-or-later

// The background of a film: the map of a frame, before the route and the
// labels.

pub(crate) mod check;
mod countries;
mod osm;
mod overview;
mod relief;
mod sources;
pub(crate) mod terrain;
mod tile_grid;
mod tiles;

use rayon::prelude::*;
use tiny_skia::{IntSize, Pixmap};

use crate::view::View;
use crate::{Error, FrameSize, Job, MapKind, MapNotice, MapStyle, Network, Settings, Stage};
pub(crate) use countries::{Country, corners, countries, country_at};
pub(crate) use osm::{Feature, peaks, place_name, settlements};
pub(crate) use overview::{Highlighted, overview};
use relief::Relief;
use sources::{SATELLITE_CREDIT, Source, TERRAIN_CREDIT};
use tiles::Tiled;

// Red, green and blue from 0 to 1.
type Rgb = [f32; 3];

// How bright each kind of photo or map is on the film. Satellite imagery
// takes its relief from the light of the terrain drawing; aerial photos
// have their own shadows and take a little of it.
const SATELLITE_LIGHT: f32 = 1.14;
const SATELLITE_IN_HOLES_LIGHT: f32 = 0.95;
const AERIAL_LIGHT: f32 = 0.76;
const AERIAL_RELIEF: f32 = 0.16;
const MAP_LIGHT: f32 = 0.80;
// What fills holes over less of the frame than this is not seen, so it gets
// no credit.
const CREDITED_HOLES: f64 = 0.001;

const TERRAIN_MAP_CREDIT: &str = "Terrain: Mapterhorn. Map: © OpenStreetMap (ODbL)";
const NAMES_CREDIT: &str = "; Names: © OpenStreetMap (ODbL)";

const ROADS: Rgb = [1.0, 1.0, 1.0];
const ROADS_SHARE: f32 = 0.30;
const WATER: Rgb = [0.27, 0.52, 0.64];

// The maps the camera of the intro comes down to reach this share of the
// frame beyond each of its edges.
const MARGIN: f64 = 0.15;

pub(crate) fn margin_px(frame: FrameSize) -> (u32, u32) {
    let share = |side: u32| (f64::from(side) * MARGIN) as u32;
    (share(frame.width), share(frame.height))
}

pub(crate) struct Background {
    pub(crate) pixmap: Pixmap,
    // The map with a margin around the frame and without the darkness
    // under the texts, when it was asked for, and what it shows.
    pub(crate) wide: Option<(Pixmap, View)>,
    // The elevation of the ground at each pixel, in metres.
    pub(crate) ground_m: Vec<f32>,
    // What OpenStreetMap has in the frame.
    pub(crate) features: Vec<Feature>,
    // Whom to credit for what is in the frame.
    pub(crate) credit: String,
}

pub(crate) fn background(
    frame: &View,
    with_margin: bool,
    // Where the light comes from: degrees from north and above the ground.
    (country, sun_deg): (Option<&Country>, (f64, f64)),
    settings: &Settings,
    network: &Network,
    job: &Job,
) -> Result<Background, Error> {
    let kind = tile_map(&settings.map, country, job);
    let features = if settings.map_features {
        osm::features(frame, network, job)?
    } else {
        Vec::new()
    };
    let margin = if with_margin {
        margin_px(frame.size)
    } else {
        (0, 0)
    };
    let view = &frame.with_margin(margin);
    let elevation_m = terrain::elevation_m(view, network, job)?;
    job.progress(Stage::Background, 0, 0);
    let mut relief = relief::relief(&elevation_m, view, sun_deg, true);
    job.check()?;
    let ground_m = std::mem::take(&mut relief.ground_m);
    let (mut picture, mut credit, show_features) = match downloaded(kind, view, network, job)? {
        None => (relief.picture, TERRAIN_MAP_CREDIT.to_owned(), true),
        Some((kind, tiled)) => {
            // Other maps have their own roads and lakes, and photos show them.
            let show_features = matches!(kind, TileMap::Satellite);
            let (picture, credit) = laid_over(relief, &kind, tiled, view, network, job)?;
            (picture, credit, show_features)
        }
    };
    if show_features && !features.is_empty() {
        let drawn = osm::draw(&features, view);
        let share = |covered: &u8| f32::from(*covered) / 255.0;
        picture
            .par_iter_mut()
            .zip(drawn.roads.data())
            .zip(drawn.water.data())
            .for_each(|((pixel, road), water)| {
                let with_roads = mixed(*pixel, ROADS, share(road) * ROADS_SHARE);
                *pixel = mixed(with_roads, WATER, share(water));
            });
    }
    job.check()?;
    if !features.is_empty() && !credit.contains("OpenStreetMap") {
        // The names on the map are still its own.
        credit += NAMES_CREDIT;
    }
    style(&mut picture, settings.map_style);
    let wide = with_margin.then(|| (pixmap(&picture, view.size, |_, _| 1.0), *view));
    let width = view.size.width as usize;
    let picture = inside(&picture, width, margin);
    let light = scrim(frame.size);
    let frame_width = frame.size.width as usize;
    Ok(Background {
        pixmap: pixmap(&picture, frame.size, |x, y| light[y * frame_width + x]),
        wide,
        ground_m: inside(&ground_m, width, margin),
        features,
        credit,
    })
}

// A map of tiles that is to take the place of the terrain drawing.
enum TileMap {
    Satellite,
    Aerial(Vec<Source>),
    Map(Source),
}

impl TileMap {
    fn sources(&self) -> Vec<Source> {
        match self {
            Self::Satellite => vec![sources::satellite()],
            Self::Aerial(sources) => sources.clone(),
            Self::Map(source) => vec![source.clone()],
        }
    }
}

// The map of tiles the settings ask for; None is the terrain drawing.
fn tile_map(kind: &MapKind, country: Option<&Country>, job: &Job) -> Option<TileMap> {
    match kind {
        MapKind::Terrain => None,
        MapKind::Topo => Some(TileMap::Map(sources::topo())),
        MapKind::Satellite => Some(TileMap::Satellite),
        MapKind::Tiles(url) => Some(TileMap::Map(sources::own(url))),
        MapKind::Aerial => {
            let photos = country
                .map(|country| sources::aerial(&country.code))
                .unwrap_or_default();
            Some(if photos.is_empty() {
                job.map_notice(MapNotice::NoAerialPhotos {
                    country: country.map(|country| country.name.clone()),
                });
                TileMap::Satellite
            } else {
                TileMap::Aerial(photos)
            })
        }
    }
}

// The tiles of the map asked for, or of satellite imagery in place of
// aerial photos that did not come; None leaves the terrain drawing.
fn downloaded(
    kind: Option<TileMap>,
    view: &View,
    network: &Network,
    job: &Job,
) -> Result<Option<(TileMap, Tiled)>, Error> {
    let Some(kind) = kind else {
        return Ok(None);
    };
    let trouble = match tiles::tiled(&kind.sources(), view, network, job)? {
        Ok(Some(mut tiled)) => {
            if let TileMap::Aerial(own) = &kind {
                let beyond_border = sources::aerial_near(&tiled.hole_places(view), own);
                tiled.fill_from(&beyond_border, view, network, job)?;
            }
            return Ok(Some((kind, tiled)));
        }
        Ok(None) => None,
        Err(trouble) => Some(trouble),
    };
    if let TileMap::Aerial(_) = kind {
        job.map_notice(MapNotice::SatelliteForAerial { trouble });
        return downloaded(Some(TileMap::Satellite), view, network, job);
    }
    job.map_notice(MapNotice::TerrainForMap { trouble });
    Ok(None)
}

// The map of tiles with its holes filled, and its credit.
fn laid_over(
    relief: Relief,
    kind: &TileMap,
    tiled: Tiled,
    view: &View,
    network: &Network,
    job: &Job,
) -> Result<(Vec<Rgb>, String), Error> {
    let Relief {
        picture: mut under,
        light,
        ..
    } = relief;
    let mut under_credit = TERRAIN_CREDIT.to_owned();
    if let (TileMap::Aerial(_), Some(hole)) = (kind, &tiled.hole)
        && let Ok(Some(satellite)) = tiles::tiled(&[sources::satellite()], view, network, job)?
    {
        let drawing = std::mem::take(&mut under);
        under = lit(satellite.picture, &light, |light| {
            light * SATELLITE_IN_HOLES_LIGHT
        });
        under_credit = SATELLITE_CREDIT.to_owned();
        if let Some(missing) = satellite.hole {
            let both: Vec<f32> = missing.iter().zip(hole).map(|(a, b)| a * b).collect();
            if tiles::mean(&both) >= CREDITED_HOLES {
                under_credit = format!("{SATELLITE_CREDIT}; {TERRAIN_CREDIT}");
            }
            blend(&mut under, &drawing, &missing);
        }
    }
    let credit = credit(&tiled, &under_credit);
    let mut picture = lit(tiled.picture, &light, |light| match kind {
        TileMap::Satellite => light * SATELLITE_LIGHT,
        TileMap::Aerial(_) => AERIAL_LIGHT + AERIAL_RELIEF * light,
        TileMap::Map(_) => MAP_LIGHT,
    });
    if let Some(hole) = &tiled.hole {
        blend(&mut picture, &under, hole);
    }
    Ok((picture, credit))
}

// Whom to credit for a map of tiles and for what is seen in its holes.
fn credit(tiled: &Tiled, under: &str) -> String {
    let credit = tiled.credits.join("; ");
    let hole = tiled.hole.as_deref();
    if hole.is_some_and(|hole| tiles::mean(hole) >= CREDITED_HOLES) && !credit.contains(under) {
        format!("{credit}; {under}")
    } else {
        credit
    }
}

// A picture under a light of 0 to 1 and more.
fn lit(mut picture: Vec<Rgb>, light: &[f32], strength: impl Fn(f32) -> f32 + Sync) -> Vec<Rgb> {
    picture
        .par_iter_mut()
        .zip(light)
        .for_each(|(pixel, &light)| *pixel = pixel.map(|value| (value * strength(light)).min(1.0)));
    picture
}

// Takes each pixel of `picture` towards that of `other` by its share.
fn blend(picture: &mut [Rgb], other: &[Rgb], share: &[f32]) {
    picture
        .par_iter_mut()
        .zip(other)
        .zip(share)
        .for_each(|((pixel, &other), &share)| *pixel = mixed(*pixel, other, share));
}

fn mixed(from: Rgb, to: Rgb, share: f32) -> Rgb {
    std::array::from_fn(|of| from[of] * (1.0 - share) + to[of] * share)
}

// The values of a picture `width` pixels across without a margin around it.
fn inside<T: Copy + Send + Sync>(values: &[T], width: usize, (across, down): (u32, u32)) -> Vec<T> {
    let (across, down) = (across as usize, down as usize);
    let height = values.len() / width;
    values
        .par_chunks_exact(width)
        .skip(down)
        .take(height - 2 * down)
        .flat_map_iter(|line| line[across..width - across].iter().copied())
        .collect()
}

// How bright each pixel of a frame is: darker on its left, where the texts
// are, and towards its corners.
pub(crate) fn scrim(size: FrameSize) -> Vec<f32> {
    let (width, height) = (size.width as f32, size.height as f32);
    let columns: Vec<f32> = (0..size.width)
        .map(|x| {
            let t = (((x as f32 + 0.5) / width - 0.10) / 0.37).clamp(0.0, 1.0);
            1.0 - 0.86 * (1.0 - t * t * (3.0 - 2.0 * t))
        })
        .collect();
    (0..size.height)
        .into_par_iter()
        .flat_map_iter(|y| {
            columns.iter().enumerate().map(move |(x, column)| {
                // From the middle of the frame, 1 at its edges.
                let across = (x as f32 - width / 2.0) / (width / 2.0);
                let down = (y as f32 - height / 2.0) / (height / 2.0);
                let corner = across.hypot(down) / std::f32::consts::SQRT_2;
                column * (1.0 - 0.24 * corner.powf(2.4))
            })
        })
        .collect()
}

// A picture under a light given for each column and row.
fn pixmap(picture: &[Rgb], size: FrameSize, light: impl Fn(usize, usize) -> f32 + Sync) -> Pixmap {
    let light = &light;
    let bytes: Vec<u8> = picture
        .par_chunks_exact(size.width as usize)
        .enumerate()
        .flat_map_iter(|(y, line)| {
            line.iter().enumerate().flat_map(move |(x, pixel)| {
                let [red, green, blue] =
                    pixel.map(|value| (value * light(x, y) * 255.0 + 0.5).clamp(0.0, 255.0) as u8);
                [red, green, blue, u8::MAX]
            })
        })
        .collect();
    IntSize::from_wh(size.width, size.height)
        .and_then(|size| Pixmap::from_vec(bytes, size))
        .expect("the picture has the four bytes of every pixel of the frame")
}

fn style(picture: &mut [Rgb], style: MapStyle) {
    picture
        .par_iter_mut()
        .for_each(|pixel| *pixel = styled(*pixel, style));
}

// A little more colour and light, and then the look the settings ask for.
fn styled(pixel: Rgb, style: MapStyle) -> Rgb {
    let grey = |pixel: Rgb| pixel.iter().sum::<f32>() / 3.0;
    let coloured = |pixel: Rgb, strength: f32| {
        let grey = grey(pixel);
        pixel.map(|value| grey + (value - grey) * strength)
    };
    let natural = coloured(pixel, 1.10).map(|value| (value * 1.04).clamp(0.0, 1.0));
    match style {
        MapStyle::Natural => natural,
        MapStyle::Night => {
            let dim = coloured(natural, 0.45);
            [dim[0] * 0.60 * 0.85, dim[1] * 0.76 * 0.85, dim[2] * 0.85]
        }
        MapStyle::Light => coloured(natural.map(|value| value.powf(0.62)), 0.9),
        MapStyle::Gray => [((grey(natural) - 0.4) * 1.2 + 0.42).clamp(0.0, 1.0); 3],
    }
    .map(|value| value.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::{Tiled, credit};

    #[test]
    fn only_what_is_seen_in_the_holes_gets_a_credit() {
        let with_hole_of = |pixels: usize| {
            let mut hole = vec![0.0; 10_000];
            hole[..pixels].fill(1.0);
            let tiled = Tiled {
                picture: Vec::new(),
                hole: Some(hole),
                credits: vec!["one".into(), "two".into()],
            };
            credit(&tiled, "under")
        };
        assert_eq!(with_hole_of(100), "one; two; under");
        assert_eq!(with_hole_of(1), "one; two");
    }
}
