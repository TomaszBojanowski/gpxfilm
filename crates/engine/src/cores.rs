// SPDX-License-Identifier: GPL-3.0-or-later

use std::num::NonZero;
use std::thread;

/// Has the engine draw on one core fewer than the computer has, so that the
/// window of the program always finds one. To be called before anything else
/// of the engine: from then on the number of its threads is fixed.
///
/// # Panics
///
/// When the engine has already drawn something.
pub fn leave_a_core() {
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    let pool = rayon::ThreadPoolBuilder::new().num_threads((cores - 1).max(1));
    pool.build_global()
        .expect("nothing has started the threads of the engine yet");
}
