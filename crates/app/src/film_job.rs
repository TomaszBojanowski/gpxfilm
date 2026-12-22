// SPDX-License-Identifier: GPL-3.0-or-later

//! The engine on a thread of its own: the window gives it orders and hears
//! what it tells on the loop of GLib, and never waits for it.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use gpxfilm_engine::{
    Encoder, Encoding, Error, Event, Frame, FrameSize, Job, Network, Scene, Settings, Stage, Track,
    TrackOptions, export_through, read_track, rough_frame,
};
use gtk::{gdk, glib};

// Progress reaches the window at most this often.
const PROGRESS_PAUSE: Duration = Duration::from_millis(50);

/// The film the window works on.
#[derive(Clone)]
pub(crate) struct Film {
    pub(crate) gpx: PathBuf,
    pub(crate) options: TrackOptions,
    pub(crate) settings: Settings,
    pub(crate) network: Network,
}

/// How a film becomes a file.
#[derive(Clone)]
pub(crate) struct Export {
    pub(crate) size: FrameSize,
    pub(crate) fps: u32,
    pub(crate) encoding: Encoding,
    pub(crate) music: Option<PathBuf>,
    /// A folder for pictures for slides.
    pub(crate) slides: Option<PathBuf>,
    pub(crate) output: PathBuf,
}

pub(crate) enum Order {
    /// The scene of a film, to take frames from.
    Prepare(Film),
    /// The frame of a scene at a time of its film.
    Frame { scene: Arc<Scene>, at_s: f64 },
    /// The whole film as a file.
    Export(Film, Export),
}

pub(crate) enum Told {
    Event(Event),
    /// The file is read: its track, and a rough frame to show until the
    /// scene is there.
    Read {
        track: Arc<Track>,
        rough: Option<gdk::MemoryTexture>,
    },
    Prepared(Arc<Scene>),
    Frame(gdk::MemoryTexture),
    /// The film is made.
    Exported,
}

pub(crate) type Heard = Result<Told, Error>;

/// Orders of one kind, such as previews: a new one stops the one before,
/// and nothing more is heard of that.
#[derive(Default)]
pub(crate) struct Orders {
    last: RefCell<Last>,
}

#[derive(Default)]
struct Last {
    number: u32,
    job: Option<Arc<Job>>,
}

impl Orders {
    /// Starts an order on a thread of its own. What the engine tells goes
    /// to `heard` on the loop of the thread that calls this; the last of it
    /// is the result or an error.
    pub(crate) fn start(self: &Rc<Self>, order: Order, heard: impl Fn(Heard) + 'static) {
        self.stop();
        let (tell, told) = async_channel::unbounded();
        let job = Arc::new(Job::new(events_to(tell.clone())));
        let number = {
            let mut last = self.last.borrow_mut();
            last.number += 1;
            last.job = Some(Arc::clone(&job));
            last.number
        };
        thread::spawn(move || {
            let result = fill(order, &job, |told| {
                let _ = tell.send_blocking(Ok(told));
            });
            // Nobody listens when the window is gone.
            let _ = tell.send_blocking(result);
        });
        let orders = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Ok(told) = told.recv().await {
                let is_last = |orders: Rc<Self>| orders.last.borrow().number == number;
                if !orders.upgrade().is_some_and(is_last) {
                    return;
                }
                heard(told);
            }
        });
    }

    /// Asks the engine to stop what it was ordered last.
    pub(crate) fn stop(&self) {
        if let Some(job) = &self.last.borrow().job {
            job.cancel();
        }
    }
}

impl Drop for Orders {
    fn drop(&mut self) {
        self.stop();
    }
}

// Every event, but progress within a stage only now and then: 4K frames
// come faster than anyone reads their number.
fn events_to(tell: async_channel::Sender<Heard>) -> impl Fn(Event) + Send + Sync {
    let last: Mutex<Option<(Stage, Instant)>> = Mutex::new(None);
    move |event| {
        if let Event::Progress(progress) = &event {
            let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
            // The terrain of each map of the intro is a part of that stage.
            let is_part = |(stage, _)| stage == Stage::Intro && progress.stage == Stage::Terrain;
            if last.is_some_and(is_part) {
                return;
            }
            let is_soon = last.is_some_and(|(stage, at)| {
                stage == progress.stage && at.elapsed() < PROGRESS_PAUSE
            });
            if is_soon && progress.done < progress.total {
                return;
            }
            *last = Some((progress.stage, Instant::now()));
        }
        // Nobody listens when the window is gone.
        let _ = tell.send_blocking(Ok(Told::Event(event)));
    }
}

// Does what an order asks for. The last thing it says is the result, what
// comes before goes to `tell`.
fn fill(order: Order, job: &Job, tell: impl Fn(Told)) -> Heard {
    match order {
        Order::Prepare(film) => {
            let track = read_track(&film.gpx, &film.options, Some(&film.network), job)?;
            let rough = rough_frame(&track, film.settings.size, film.settings.color);
            let rough = rough.as_ref().map(texture);
            let track = Arc::new(track);
            tell(Told::Read {
                track: Arc::clone(&track),
                rough,
            });
            let scene = Scene::new(&track, &film.settings, &film.network, job)?;
            Ok(Told::Prepared(Arc::new(scene)))
        }
        Order::Frame { scene, at_s } => Ok(Told::Frame(texture(&scene.frame_at(at_s)))),
        Order::Export(film, wanted) => {
            // A missing encoder is told before the work on the film.
            let encoder = Encoder::find(&wanted.encoding, Path::new("ffmpeg"), job)?;
            let track = read_track(&film.gpx, &film.options, Some(&film.network), job)?;
            let settings = Settings {
                size: wanted.size,
                fps: wanted.fps,
                ..film.settings
            };
            let scene = Scene::new(&track, &settings, &film.network, job)?;
            if let Some(slides) = &wanted.slides {
                scene.save_slides(slides)?;
            }
            let music = wanted.music.as_deref();
            // In a sandbox the chosen file is all that can be written there.
            let folder = film.network.cache.join("unfinished");
            export_through(&folder, &scene, &encoder, music, &wanted.output, job)?;
            Ok(Told::Exported)
        }
    }
}

// Made here, not by the window: it copies the whole frame.
fn texture(frame: &Frame) -> gdk::MemoryTexture {
    let size = frame.size();
    let stride = frame.rgba().len() / size.height as usize;
    gdk::MemoryTexture::new(
        size.width as i32,
        size.height as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from(frame.rgba()),
        stride,
    )
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "a panic is how a test fails")]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;

    use gpxfilm_engine::{Error, FrameSize, Network, Settings, TrackOptions};
    use gtk::glib;

    use super::{Film, Heard, Order, Orders, Told};

    fn film(gpx: &str, width: u32) -> Film {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        Film {
            gpx: fixtures.join(gpx),
            options: TrackOptions::default(),
            settings: Settings {
                size: FrameSize {
                    width,
                    height: width * 9 / 16,
                },
                map_features: false,
                ..Settings::default()
            },
            network: Network {
                terrain: "http://127.0.0.1:1".into(),
                ..Network::new(fixtures.join("cache"))
            },
        }
    }

    // Runs `test` with a loop of its own, and gives it what turns the loop
    // until something holds.
    fn with_loop(test: impl FnOnce(&dyn Fn(&dyn Fn() -> bool))) {
        let context = glib::MainContext::new();
        let turn = |until: &dyn Fn() -> bool| {
            while !until() {
                context.iteration(true);
            }
        };
        context.with_thread_default(|| test(&turn)).unwrap();
    }

    fn prepared(told: &Heard) -> Option<u32> {
        match told {
            Ok(Told::Prepared(scene)) => Some(scene.map().size().width),
            _ => None,
        }
    }

    #[test]
    fn a_new_order_stops_the_last_one_and_silences_it() {
        with_loop(|turn_until| {
            let orders = Rc::new(Orders::default());
            let heard: Rc<RefCell<Vec<(u32, Heard)>>> = Rc::default();
            let hear = |number| {
                let heard = Rc::clone(&heard);
                move |told| heard.borrow_mut().push((number, told))
            };
            orders.start(Order::Prepare(film("SLAD.gpx", 1280)), hear(1));
            turn_until(&|| !heard.borrow().is_empty());
            let first = heard.borrow().len();
            orders.start(Order::Prepare(film("SLAD.gpx", 640)), hear(2));
            let is_done = |heard: &(u32, Heard)| prepared(&heard.1).is_some();
            turn_until(&|| heard.borrow().last().is_some_and(is_done));
            let heard = heard.borrow();
            assert!(heard[..first].iter().all(|(number, _)| *number == 1));
            assert!(heard[first..].iter().all(|(number, _)| *number == 2));
            assert_eq!(heard.last().and_then(|(_, told)| prepared(told)), Some(640));
        });
    }

    #[test]
    fn a_scene_comes_after_its_track_and_gives_frames() {
        with_loop(|turn_until| {
            let orders = Rc::new(Orders::default());
            let heard: Rc<RefCell<Vec<Heard>>> = Rc::default();
            let start = |order| {
                let heard = Rc::clone(&heard);
                orders.start(order, move |told| heard.borrow_mut().push(told));
            };
            start(Order::Prepare(film("SLAD.gpx", 640)));
            turn_until(&|| heard.borrow().last().and_then(prepared).is_some());
            let read = heard.borrow().iter().any(|told| {
                matches!(told, Ok(Told::Read { track, rough: Some(_) })
                    if track.title() == "Tre Cime di Lavaredo")
            });
            assert!(read);
            let Some(Ok(Told::Prepared(scene))) = heard.borrow_mut().pop() else {
                panic!("the last thing heard is no scene");
            };
            start(Order::Frame { scene, at_s: 1.0 });
            let is_frame = |told: &Heard| matches!(told, Ok(Told::Frame(_)));
            turn_until(&|| heard.borrow().last().is_some_and(is_frame));
        });
    }

    #[test]
    fn an_order_that_fails_or_is_stopped_tells_why() {
        with_loop(|turn_until| {
            let orders = Rc::new(Orders::default());
            let ended: Rc<RefCell<Option<Error>>> = Rc::default();
            let start = |gpx: &str| {
                let ended = Rc::clone(&ended);
                orders.start(Order::Prepare(film(gpx, 640)), move |told| {
                    if let Err(error) = told {
                        ended.replace(Some(error));
                    }
                });
            };
            start("no-such-file.gpx");
            turn_until(&|| ended.borrow().is_some());
            assert!(matches!(ended.take(), Some(Error::ReadFile { .. })));
            start("SLAD.gpx");
            orders.stop();
            turn_until(&|| ended.borrow().is_some());
            assert!(matches!(ended.take(), Some(Error::Cancelled)));
        });
    }
}
