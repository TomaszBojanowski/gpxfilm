// SPDX-License-Identifier: GPL-3.0-or-later

//! Debug builds only: how late the loop of the window gets while the
//! engine works. `GPXFILM_DEBUG_SMOOTHNESS`
//! names a GPX file: the window opens it, its slider moves faster than the
//! frames are drawn, and then the film is exported. The longest delay of
//! each part is printed, and the program ends (tests/smoothness.sh, which
//! judges them). `GPXFILM_DEBUG_SIZE=3840x2160` is the size of the exported
//! film.

use std::cell::Cell;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gpxfilm_engine::{Encoding, Event, FrameSize, Network, Settings, TrackOptions};
use gtk::glib;

use crate::film_job::{Export, Film, Order, Orders, Told};
use crate::film_page::FilmPage;
use crate::window::GpxfilmWindow;

// How often the loop is asked to come by.
const TICK: Duration = Duration::from_millis(5);
const IDLE: Duration = Duration::from_secs(1);
const FRAMES: u32 = 20;
// As a finger on the slider of time: sometimes before the last frame is
// drawn.
const FRAME_PAUSE: Duration = Duration::from_millis(50);

pub(crate) fn check_if_asked(app: &adw::Application, window: &GpxfilmWindow) {
    let Ok(gpx) = env::var("GPXFILM_DEBUG_SMOOTHNESS") else {
        return;
    };
    glib::spawn_future_local(glib::clone!(
        #[weak]
        app,
        #[weak]
        window,
        async move {
            check(&window, gpx).await;
            app.quit();
        }
    ));
}

async fn check(window: &GpxfilmWindow, gpx: String) {
    let delays = watch_loop();
    glib::timeout_future(IDLE).await;
    tell("idle", &delays);

    window.open(gpx.clone().into());
    let page = window.film_page();
    until_ready(&page).await;
    tell("opening", &delays);

    for at in 0..FRAMES {
        page.seek(f64::from(at));
        glib::timeout_future(FRAME_PAUSE).await;
    }
    until_ready(&page).await;
    tell("slider", &delays);

    export(gpx).await;
    tell("export", &delays);
}

async fn export(gpx: String) {
    let output = glib::user_cache_dir().join("smoothness.mp4");
    let film = Film {
        gpx: gpx.into(),
        options: TrackOptions::default(),
        settings: Settings {
            map_features: false,
            ..Settings::default()
        },
        network: Network::new(glib::user_cache_dir().join("gpxfilm")),
    };
    let wanted = Export {
        size: export_size().unwrap_or(FrameSize {
            width: 1280,
            height: 720,
        }),
        fps: 60,
        encoding: Encoding::default(),
        music: None,
        slides: None,
        output: output.clone(),
    };
    let orders = Rc::new(Orders::default());
    let (say, ended) = async_channel::bounded(1);
    orders.start(Order::Export(film, wanted), move |heard| {
        let result = match heard {
            Ok(Told::Exported) => Ok(()),
            Ok(Told::Event(Event::Notice(notice))) => return print(&format!("notice: {notice}")),
            Ok(_) => return,
            Err(error) => Err(error.to_string()),
        };
        // The check may have ended.
        let _ = say.try_send(result);
    });
    if let Ok(Err(error)) = ended.recv().await {
        print(&format!("error: {error}"));
    }
    if let Err(error) = fs::remove_file(&output) {
        print(&format!("error: no film was made: {error}"));
    }
}

async fn until_ready(page: &FilmPage) {
    while page.is_busy() {
        glib::timeout_future(TICK).await;
    }
}

fn export_size() -> Option<FrameSize> {
    let size = env::var("GPXFILM_DEBUG_SIZE").ok()?;
    let (width, height) = size.split_once('x')?;
    Some(FrameSize {
        width: width.parse().ok()?,
        height: height.parse().ok()?,
    })
}

// The longest delays of the loop since they were last told.
#[derive(Default)]
struct Delays {
    // Without the time the thread was ready but had no core: on a busy
    // computer that is most of a delay, and nothing the window does.
    own: Cell<Duration>,
    whole: Cell<Duration>,
}

fn watch_loop() -> Rc<Delays> {
    let delays = Rc::new(Delays::default());
    let seen = Rc::clone(&delays);
    let mut last = Instant::now();
    let mut coreless = without_core();
    glib::timeout_add_local(TICK, move || {
        let whole = last.elapsed().saturating_sub(TICK);
        let now = without_core();
        let own = whole.saturating_sub(now.saturating_sub(coreless));
        seen.own.set(seen.own.get().max(own));
        seen.whole.set(seen.whole.get().max(whole));
        coreless = now;
        last = Instant::now();
        glib::ControlFlow::Continue
    });
    delays
}

// How long this thread was ready to run and had no core, since its start.
// None of it where the kernel does not count it: the test is then stricter.
fn without_core() -> Duration {
    let counted = fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    let nanoseconds = counted.split_whitespace().nth(1);
    Duration::from_nanos(nanoseconds.and_then(|text| text.parse().ok()).unwrap_or(0))
}

fn tell(part: &str, delays: &Delays) {
    let ms = |delay: &Cell<Duration>| delay.take().as_secs_f64() * 1000.0;
    let (own, whole) = (ms(&delays.own), ms(&delays.whole));
    print(&format!(
        "{part}: {own:.1} ms, {whole:.1} ms with the waiting for a core"
    ));
}

fn print(line: &str) {
    // The script that reads this fails when a line is missing.
    let _ = writeln!(io::stdout(), "{line}");
}
