// SPDX-License-Identifier: GPL-3.0-or-later

//! On its own: the threads of the engine are made once in a program.

use std::num::NonZero;
use std::thread;

#[test]
fn a_core_is_left_to_the_window() {
    gpxfilm_engine::leave_a_core();
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    assert_eq!(rayon::current_num_threads(), (cores - 1).max(1));
}
