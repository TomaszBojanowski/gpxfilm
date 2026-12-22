// SPDX-License-Identifier: GPL-3.0-or-later

// Small numeric tools of the track code, on plain slices.

// The middle value; the mean of the two middle ones for an even count.
// NaN for no values.
pub(crate) fn median(values: &[f64]) -> f64 {
    percentile(values, 50.0)
}

// The value below which `percent` of the values lie, between two values
// when it falls between them. NaN for no values.
pub(crate) fn percentile(values: &[f64], percent: f64) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let at = percent / 100.0 * (sorted.len() - 1) as f64;
    let below = at.floor() as usize;
    let above = (below + 1).min(sorted.len() - 1);
    sorted[below] + (sorted[above] - sorted[below]) * (at - below as f64)
}

// `ys` at `x`, on the line through the points (`xs`, `ys`); `xs` rises.
// Outside the points the first or the last `ys`.
pub(crate) fn interpolate(x: f64, xs: &[f64], ys: &[f64]) -> f64 {
    let above = xs.partition_point(|&known| known <= x);
    if above == 0 {
        return ys[0];
    }
    if above == xs.len() {
        return ys[xs.len() - 1];
    }
    let (from, to) = (above - 1, above);
    ys[from] + (ys[to] - ys[from]) * (x - xs[from]) / (xs[to] - xs[from])
}

// Each value averaged with its neighbours in a window of `window` values
// around it; beyond the ends the first and the last value repeat.
pub(crate) fn moving_average(values: &[f64], window: usize) -> Vec<f64> {
    // An even window reaches one value farther back than ahead.
    let back = window / 2;
    let last = values.len() as isize - 1;
    (0..values.len() as isize)
        .map(|at| {
            let around = at - back as isize..at - back as isize + window as isize;
            around
                .map(|near| values[near.clamp(0, last) as usize])
                .sum::<f64>()
                / window as f64
        })
        .collect()
}

// The stretches of equal neighbours: where each starts, where it ends (one
// past its last value), and its value.
pub(crate) fn runs(values: &[bool]) -> Vec<(usize, usize, bool)> {
    let mut found = Vec::new();
    let mut start = 0;
    for end in 1..=values.len() {
        if end == values.len() || values[end] != values[start] {
            found.push((start, end, values[start]));
            start = end;
        }
    }
    found
}

// Whether each value but the first is above every value before it.
pub(crate) fn above_all_before(values: &[f64]) -> Vec<bool> {
    let mut highest = f64::NEG_INFINITY;
    let mut above = Vec::with_capacity(values.len().saturating_sub(1));
    for pair in values.windows(2) {
        highest = highest.max(pair[0]);
        above.push(pair[1] > highest);
    }
    above
}

// The sum of the steps before each place along a way: 0 at its start.
pub(crate) fn running_sum(steps: impl IntoIterator<Item = f64>) -> Vec<f64> {
    let mut sum = 0.0;
    std::iter::once(0.0)
        .chain(steps.into_iter().map(|step| {
            sum += step;
            sum
        }))
        .collect()
}
