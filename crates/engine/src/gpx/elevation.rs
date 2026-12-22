// SPDX-License-Identifier: GPL-3.0-or-later

use super::points::Point;
use super::step_lengths_m;
use crate::UnusableElevation;

// Anything outside is a placeholder such as -20000 (Zepp Life).
const LOWEST_M: f64 = -1000.0;
const HIGHEST_M: f64 = 9000.0;
// With fewer of its points having an elevation than this share,
const KNOWN_SHARE: f64 = 0.9;
// or a stretch without elevation longer than this, the track does not
// take its elevation from the file. Shorter gaps are filled later.
const LONGEST_GAP_M: f64 = 200.0;

// The points with placeholder elevations taken out, or with no elevation
// at all when what is left is not usable; then also why.
#[expect(
    clippy::float_cmp,
    reason = "a placeholder is the very same number at every point"
)]
pub(crate) fn with_clean_elevation(
    mut points: Vec<Point>,
) -> (Vec<Point>, Option<UnusableElevation>) {
    for point in &mut points {
        point.elevation_m = point
            .elevation_m
            .filter(|m| m.is_finite() && *m > LOWEST_M && *m < HIGHEST_M);
    }
    let known: Vec<(usize, f64)> = points
        .iter()
        .enumerate()
        .filter_map(|(at, point)| Some((at, point.elevation_m?)))
        .collect();
    let Some(&(first_known, first_m)) = known.first() else {
        return (points, None);
    };
    let why = if known.len() > 1 && known.iter().all(|(_, m)| *m == first_m) {
        Some(UnusableElevation::Flat {
            elevation_m: first_m,
        })
    } else if known.len() as f64 <= KNOWN_SHARE * points.len() as f64 {
        Some(UnusableElevation::Sparse {
            percent: 100 * known.len() / points.len(),
        })
    } else if known.len() < points.len() {
        // How far along the track each point is.
        let mut along_m = vec![0.0];
        for step in step_lengths_m(&points) {
            along_m.push(along_m[along_m.len() - 1] + step);
        }
        let last_known = known[known.len() - 1].0;
        let inner = known
            .windows(2)
            .filter(|pair| pair[1].0 - pair[0].0 > 1)
            .map(|pair| along_m[pair[1].0] - along_m[pair[0].0]);
        let longest = inner
            .chain([
                along_m[first_known],
                along_m[along_m.len() - 1] - along_m[last_known],
            ])
            .fold(f64::NEG_INFINITY, f64::max);
        (longest > LONGEST_GAP_M).then_some(UnusableElevation::Gap { length_m: longest })
    } else {
        None
    };
    if why.is_some() {
        for point in &mut points {
            point.elevation_m = None;
        }
    }
    (points, why)
}
