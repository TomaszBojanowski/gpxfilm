// SPDX-License-Identifier: GPL-3.0-or-later

// Map backgrounds from tile and WMS servers, the holes of one source
// filled from the next ones.

mod hole;
mod layer;
#[cfg(test)]
mod tests;
mod tile;

use std::cell::Cell;
use std::time::Duration;

use super::sources::Source;
use super::{Rgb, mixed};
use crate::view::View;
use crate::{Error, Job, MapNotice, Network, SourceTrouble};
use layer::{Asking, Layer, Stop};
pub(super) use tile::{Got, Tile, tile, tile_px};

// A later source takes the place of the base only when it covers clearly
// more of the frame, and none is looked for once the base is nearly whole.
const CLEARLY_MORE: f64 = 0.02;
const NEARLY_WHOLE: f64 = 0.03;
// Holes over less of the frame than this are none, and a source that
// fills less than this is not used.
const NO_HOLES: f64 = 0.003;
const WORTH_FILLING: f64 = 0.005;
// About this many places stand for all the pixels of the holes.
const PLACES: usize = 500;
// The servers beyond a border that do not answer keep the film waiting no
// longer than this, all together.
const PATIENCE_BEYOND_BORDER: Duration = Duration::from_secs(10);

// The background from all the sources it took.
pub(super) struct Tiled {
    pub(super) picture: Vec<Rgb>,
    pub(super) hole: Option<Vec<f32>>,
    pub(super) credits: Vec<String>,
}

impl SourceTrouble {
    fn new(source: &Source, missing: usize, tiles: usize) -> Self {
        Self {
            source: source.credit.clone(),
            missing: missing as u32,
            tiles: tiles as u32,
        }
    }
}

// The background from the first source that covers the middle of the
// frame, its holes filled from the next ones; None when no source reaches
// there. The error inside is that of a server that may have this frame but
// does not answer or leaves too many holes.
pub(super) fn tiled(
    sources: &[Source],
    view: &View,
    network: &Network,
    job: &Job,
) -> Result<Result<Option<Tiled>, SourceTrouble>, Error> {
    let near: Vec<&Source> = sources
        .iter()
        .filter(|source| source.reaches(view))
        .collect();
    let ask = |at: usize, probe: bool| {
        let asking = Asking {
            source: near[at],
            view,
            network,
            job,
            holes: None,
            patience: None,
        };
        match asking.layer(probe) {
            Ok(layer) => Ok(Ok(layer)),
            Err(Stop::Down(trouble)) => Ok(Err(trouble)),
            Err(Stop::Ended(error)) => Err(error),
        }
    };
    // The last trouble with each source: one that is down, or one passed
    // over with tiles missing.
    let mut down: Vec<Option<SourceTrouble>> = vec![None; near.len()];
    let mut short: Vec<Option<SourceTrouble>> = vec![None; near.len()];
    let mut best: Option<(usize, Layer)> = None;
    for at in 0..near.len() {
        let layer = match ask(at, true)? {
            Ok(Some(layer)) => layer,
            Ok(None) => continue,
            Err(trouble) => {
                down[at] = Some(trouble);
                continue;
            }
        };
        if layer.missing > 0 {
            short[at] = Some(SourceTrouble::new(near[at], layer.missing, layer.tiles));
        }
        let clearly_more = |best: &Layer| layer.empty_share < best.empty_share - CLEARLY_MORE;
        if best.as_ref().is_none_or(|(_, best)| clearly_more(best)) {
            let whole = layer.empty_share <= NEARLY_WHOLE;
            best = Some((at, layer));
            if whole {
                break;
            }
        }
    }
    let first_down = |down: &[Option<SourceTrouble>]| down.iter().flatten().next().cloned();
    let Some((base, layer)) = best else {
        // A server that did not answer may have this place.
        return Ok(first_down(&down).map_or(Ok(None), Err));
    };
    let mut tiled = Tiled {
        picture: layer.picture,
        hole: layer.hole,
        credits: vec![near[base].credit.clone()],
    };
    // A track on the border of two regions.
    for at in 0..near.len() {
        if !tiled.has_holes() {
            break;
        }
        if at == base || down[at].is_some() {
            continue;
        }
        match ask(at, false)? {
            Ok(Some(layer)) => {
                if tiled.fill(&layer) {
                    tiled.credits.push(near[at].credit.clone());
                }
            }
            Ok(None) => {}
            Err(trouble) => down[at] = Some(trouble),
        }
    }
    if tiled.has_holes()
        && let Some(trouble) = first_down(&down)
    {
        // The rest of the frame may be on the server that did not answer.
        return Ok(Err(trouble));
    }
    for (at, trouble) in down.into_iter().zip(short).enumerate() {
        let Some(trouble) = trouble.0.or(trouble.1).filter(|_| at != base) else {
            continue;
        };
        job.map_notice(if at < base {
            MapNotice::SourcePassedOver {
                trouble,
                used: near[base].credit.clone(),
            }
        } else {
            MapNotice::GapsFilledElsewhere { trouble }
        });
    }
    Ok(Ok(Some(tiled)))
}

impl Tiled {
    // Fills the holes from `sources`, asked only for the tiles over them. The
    // rest of the frame stays as it is, whatever these servers answer.
    pub(super) fn fill_from(
        &mut self,
        sources: &[Source],
        view: &View,
        network: &Network,
        job: &Job,
    ) -> Result<(), Error> {
        let patience = Cell::new(PATIENCE_BEYOND_BORDER);
        for source in sources.iter().filter(|source| source.reaches(view)) {
            if patience.get().is_zero()
                || self
                    .hole
                    .as_deref()
                    .is_none_or(|hole| mean(hole) < WORTH_FILLING)
            {
                break;
            }
            let asking = Asking {
                source,
                view,
                network,
                job,
                holes: self.hole.as_deref(),
                patience: Some(&patience),
            };
            let is_down = match asking.layer(false) {
                Ok(Some(layer)) => {
                    if self.fill(&layer) {
                        self.credits.push(source.credit.clone());
                    }
                    layer.missing > 0
                }
                Ok(None) => false,
                Err(Stop::Down(_)) => true,
                Err(Stop::Ended(error)) => return Err(error),
            };
            if is_down {
                // How many tiles are missing says nothing: after the first
                // failure the rest were not asked for.
                let trouble = SourceTrouble::new(source, 0, 0);
                job.map_notice(MapNotice::GapsFilledElsewhere { trouble });
            }
        }
        Ok(())
    }

    // Latitudes and longitudes of places all over the holes.
    pub(super) fn hole_places(&self, view: &View) -> Vec<(f64, f64)> {
        let hole = self.hole.as_deref().unwrap_or_default();
        let pixels: Vec<usize> = (0..hole.len()).filter(|&at| hole[at] > 0.5).collect();
        let width = view.size.width as usize;
        let place = |&at: &usize| {
            let point = view.point((at % width) as f64, (at / width) as f64);
            view.projection.position_deg(point)
        };
        let step = pixels.len().div_ceil(PLACES).max(1);
        pixels.iter().step_by(step).map(place).collect()
    }

    fn has_holes(&self) -> bool {
        self.hole.as_ref().is_some_and(|hole| mean(hole) > NO_HOLES)
    }

    // Fills the holes with what `layer` has there; false when that is next
    // to nothing.
    fn fill(&mut self, layer: &Layer) -> bool {
        let Some(hole) = &self.hole else {
            return false;
        };
        let fill: Vec<f32> = match &layer.hole {
            None => hole.clone(),
            Some(empty) => hole
                .iter()
                .zip(empty)
                .map(|(hole, empty)| hole * (1.0 - empty))
                .collect(),
        };
        if mean(&fill) < WORTH_FILLING {
            return false;
        }
        let left: Vec<f32> = hole
            .iter()
            .zip(&fill)
            .map(|(hole, fill)| hole - fill)
            .collect();
        for (((pixel, &from), &fill), &left) in self
            .picture
            .iter_mut()
            .zip(&layer.picture)
            .zip(&fill)
            .zip(&left)
        {
            if fill > 0.0 {
                // What is left of the hole is laid over both later.
                *pixel = mixed(*pixel, from, fill / (1.0 - left));
            }
        }
        self.hole = left.iter().any(|&left| left > 0.0).then_some(left);
        true
    }
}

pub(super) fn mean(values: &[f32]) -> f64 {
    values.iter().copied().map(f64::from).sum::<f64>() / values.len() as f64
}
