// SPDX-License-Identifier: GPL-3.0-or-later

//! The map of a film, with servers on this computer in place of the real
//! ones: no test asks the network. The pictures expected are backgrounds
//! drawn by the reference program, the Python gpxfilm 0.2.1, from the same
//! tiles and the same data.

#![expect(clippy::unwrap_used, reason = "a panic is how a test fails")]

#[expect(dead_code, reason = "the tests of the film use the rest")]
mod server;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use gpxfilm_engine::{
    Error, Event, FrameSize, Job, MapKind, MapNotice, MapStyle, Network, Notice, Scene, Settings,
    Track, TrackOptions, read_track,
};
use server::{Reply, Server};

const DAY: Duration = Duration::from_hours(24);

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

// An empty folder for the files of one test.
fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("map")
        .join(test);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn terrain_address(server: &Server) -> String {
    format!("{}/{{z}}/{{x}}/{{y}}.webp", server.address)
}

// The services of a test, with an empty cache.
fn network(test: &str, terrain: &Server, overpass: &[&Server]) -> Network {
    Network {
        terrain: terrain_address(terrain),
        overpass: overpass
            .iter()
            .map(|server| server.address.clone())
            .collect(),
        nominatim: "http://127.0.0.1:1".into(),
        ..Network::new(folder(test))
    }
}

fn settings() -> Settings {
    Settings {
        size: FrameSize {
            width: 480,
            height: 270,
        },
        fps: 5,
        route_duration_s: 2.0,
        map_features: false,
        ..Settings::default()
    }
}

fn track(gpx: &Path, network: Option<&Network>) -> (Track, Vec<Notice>) {
    let (job, notices) = listening();
    let track = read_track(gpx, &TrackOptions::default(), network, &job).unwrap();
    (track, notices.lock().unwrap().clone())
}

fn slad() -> Track {
    track(&fixture("SLAD.gpx"), None).0
}

// A job and the notices it hears.
fn listening() -> (Job, Arc<Mutex<Vec<Notice>>>) {
    let notices = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&notices);
    let job = Job::new(move |event| {
        if let Event::Notice(notice) = event {
            heard.lock().unwrap().push(notice);
        }
    });
    (job, notices)
}

fn drawn(settings: &Settings, network: &Network) -> (Scene, Vec<MapNotice>) {
    let (job, notices) = listening();
    let scene = Scene::new(&slad(), settings, network, &job).unwrap();
    let notices = notices
        .lock()
        .unwrap()
        .iter()
        .map(|notice| match notice {
            Notice::Map(notice) => notice.clone(),
            other => panic!("{other}"),
        })
        .collect();
    (scene, notices)
}

// The mean difference between the values of two pictures, and the share of
// values that differ by more than `far`.
fn difference(ours: &[u8], theirs: &[u8], far: u8) -> (f64, f64) {
    assert_eq!(ours.len(), theirs.len());
    let apart = || ours.iter().zip(theirs).map(|(a, b)| a.abs_diff(*b));
    let count = ours.len() as f64;
    (
        apart().map(f64::from).sum::<f64>() / count,
        apart().filter(|apart| *apart > far).count() as f64 / count,
    )
}

fn reference(name: &str) -> Vec<u8> {
    let png = fs::read(fixture(&format!("maps/{name}.png"))).unwrap();
    image::load_from_memory(&png)
        .unwrap()
        .into_rgba8()
        .into_raw()
}

// Every file under a folder.
fn files(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .unwrap()
        .flat_map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

#[test]
fn the_terrain_is_drawn_as_the_reference_program_draws_it() {
    let terrain = Server::start(server::terrain);
    let network = network("terrain", &terrain, &[]);
    for (style, name) in [
        (MapStyle::Night, "night"),
        (MapStyle::Light, "light"),
        (MapStyle::Gray, "gray"),
    ] {
        let settings = Settings {
            map_style: style,
            ..settings()
        };
        let (scene, notices) = drawn(&settings, &network);
        let expected = reference(&format!("terrain-{name}"));
        let (mean, far) = difference(scene.map().rgba(), &expected, 2);
        assert!(mean < 0.1 && far == 0.0, "{name}: {mean} {far}");
        assert_eq!(
            scene.map_credit(),
            "Terrain: Mapterhorn. Map: © OpenStreetMap (ODbL)"
        );
        assert!(notices.is_empty());
    }
}

#[test]
fn tiles_are_downloaded_once_and_the_server_learns_who_asks() {
    let terrain = Server::start(server::terrain);
    let network = network("once", &terrain, &[]);
    let first = drawn(&settings(), &network).0;
    let asked = terrain.asked();
    assert!(!asked.is_empty());
    for asked in &asked {
        assert!(
            asked.user_agent.starts_with("gpxfilm/"),
            "{}",
            asked.user_agent
        );
    }
    let second = drawn(&settings(), &network).0;
    assert_eq!(terrain.asked().len(), asked.len());
    assert!(first.map().rgba() == second.map().rgba());
}

#[test]
fn a_level_the_terrain_model_does_not_have_is_replaced_by_a_coarser_one() {
    let terrain = Server::start(|asked| {
        if asked.path.starts_with("/12/") {
            Reply::error(404)
        } else {
            server::terrain(asked)
        }
    });
    let network = network("coarser", &terrain, &[]);
    drawn(&settings(), &network);
    let levels: Vec<String> = terrain
        .asked()
        .iter()
        .map(|asked| asked.path[..4].to_owned())
        .collect();
    assert_eq!(levels[0], "/12/");
    assert!(
        levels[1..].iter().all(|level| level == "/11/"),
        "{levels:?}"
    );
}

#[test]
fn no_terrain_model_is_an_error_and_leaves_nothing_in_the_cache() {
    let terrain = Server::start(|_| Reply::with("<html>Busy</html>"));
    let network = network("no-terrain", &terrain, &[]);
    let refused = Scene::new(&slad(), &settings(), &network, &Job::new(|_| {}));
    assert!(matches!(refused, Err(Error::TerrainModel { .. })));
    assert!(files(&network.cache).is_empty());
}

// Stops the job a moment after it starts; gives how long it took to end.
fn stopped(network: &Network, settings: &Settings) -> Duration {
    let job = Job::new(|_| {});
    let track = slad();
    thread::scope(|scope| {
        let work = scope.spawn(|| Scene::new(&track, settings, network, &job));
        thread::sleep(Duration::from_millis(300));
        let asked_to_stop = Instant::now();
        job.cancel();
        assert!(matches!(work.join().unwrap(), Err(Error::Cancelled)));
        asked_to_stop.elapsed()
    })
}

#[test]
fn a_stopped_download_ends_within_a_second_and_leaves_no_file() {
    // While a server is silent,
    let silent = Server::start(|_| Reply::silence());
    let waiting = network("stop-silent", &silent, &[]);
    assert!(stopped(&waiting, &settings()) < Duration::from_secs(1));
    assert!(files(&waiting.cache).is_empty());
    // in the pause before another try,
    let failing = Server::start(|_| Reply::error(503));
    let pausing = network("stop-pause", &failing, &[]);
    assert!(stopped(&pausing, &settings()) < Duration::from_secs(1));
    // and while Overpass works on its answer.
    let asking = network("stop-overpass", &failing, &[&silent]);
    let with_features = Settings {
        map_features: true,
        ..settings()
    };
    assert!(stopped(&asking, &with_features) < Duration::from_secs(1));
}

#[test]
fn overpass_servers_are_asked_in_turn_until_one_answers() {
    let terrain = Server::start(server::terrain);
    let features = fs::read_to_string(fixture("maps/features.json")).unwrap();
    let page = Server::start(|_| Reply::with("<html>The server is overloaded</html>"));
    let no_elements = Server::start(|_| Reply::with(r#"{"version": 0.6}"#));
    let gave_up = Server::start(|_| {
        Reply::with(r#"{"elements": [], "remark": "runtime error: Query timed out"}"#)
    });
    let good = Server::start(move |_| Reply::with(features.clone()));
    let network = network(
        "overpass",
        &terrain,
        &[&page, &no_elements, &gave_up, &good],
    );
    let settings = Settings {
        map_features: true,
        ..settings()
    };
    let (scene, notices) = drawn(&settings, &network);

    let reasons: Vec<&str> = notices
        .iter()
        .map(|notice| match notice {
            MapNotice::OverpassFailed { reason, .. } => reason.as_str(),
            other => panic!("{other}"),
        })
        .collect();
    let not_data = "the server sent an error page instead of data";
    assert_eq!(
        reasons,
        [not_data, not_data, "runtime error: Query timed out"]
    );
    assert!(good.asked()[0].body.starts_with("data="));
    // The roads and the lakes are where the reference program draws them;
    // the edges of its lines are drawn another way.
    let (mean, far) = difference(scene.map().rgba(), &reference("terrain-natural"), 12);
    assert!(mean < 0.3 && far < 0.005, "{mean} {far}");

    // Only the good answer was kept, and for thirty days.
    let kept = files(&network.cache.join("osm"));
    assert_eq!(kept.len(), 1);
    drawn(&settings, &network);
    assert_eq!(good.asked().len(), 1);
    let age = |days: u32| {
        let file = fs::File::options().write(true).open(&kept[0]).unwrap();
        file.set_modified(SystemTime::now() - days * DAY).unwrap();
        drawn(&settings, &network);
        good.asked().len()
    };
    assert_eq!(age(29), 1);
    assert_eq!(age(31), 2);
}

#[test]
fn a_map_without_overpass_has_no_roads_and_says_so() {
    let terrain = Server::start(server::terrain);
    let gave_up = Server::start(|_| Reply::with(r#"{"elements": [], "remark": "out of memory"}"#));
    let network = network("no-overpass", &terrain, &[&gave_up]);
    let with_features = Settings {
        map_features: true,
        ..settings()
    };
    let (scene, notices) = drawn(&with_features, &network);
    assert_eq!(notices.last(), Some(&MapNotice::NoFeatures));
    assert!(!network.cache.join("osm").exists());
    // The next film with the same network does not wait for it again.
    let asked = gave_up.asked().len();
    let (_, notices) = drawn(&with_features, &network);
    assert_eq!(notices, [MapNotice::NoFeatures]);
    assert_eq!(gave_up.asked().len(), asked);
    assert!(scene.map().rgba() == drawn(&settings(), &network).0.map().rgba());
}

// A tile of one colour.
fn even_tile(colour: [u8; 3]) -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(256, 256, image::Rgb(colour))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    png.into_inner()
}

fn own_map(tiles: &Server) -> Settings {
    Settings {
        map: MapKind::Tiles(format!("{}/{{z}}/{{x}}/{{y}}", tiles.address)),
        ..settings()
    }
}

// The colour in the middle of the right edge of the map.
fn right_edge(scene: &Scene) -> [u8; 3] {
    let rgba = scene.map().rgba()[(135 * 480 + 470) * 4..][..3].to_vec();
    rgba.try_into().unwrap()
}

#[test]
fn an_own_map_is_shown_with_the_terrain_in_its_holes() {
    let terrain = Server::start(server::terrain);
    let network = network("own", &terrain, &[]);
    // The frame lies on three columns of tiles: the western one does not
    // exist, and a tile of the eastern one fails the first time.
    let failed = AtomicBool::new(false);
    let tiles = Server::start(move |asked| {
        if asked.path.starts_with("/13/4374/") {
            Reply::error(404)
        } else if asked.path.starts_with("/13/4376/") && !failed.swap(true, Ordering::Relaxed) {
            Reply::error(503)
        } else {
            Reply::with(even_tile([200, 40, 40]))
        }
    });
    let (scene, notices) = drawn(&own_map(&tiles), &network);
    assert!(notices.is_empty(), "{notices:?}");
    let [red, green, blue] = right_edge(&scene);
    assert!(red > 100 && green < 40 && blue < 40, "{red} {green} {blue}");
    let plain = drawn(&settings(), &network).0;
    let left = |scene: &Scene| scene.map().rgba()[(135 * 480) * 4..][..4].to_vec();
    assert_eq!(left(&scene), left(&plain));
    assert_eq!(
        scene.map_credit(),
        "Map: user-supplied background. Terrain: Mapterhorn"
    );
}

#[test]
fn a_map_that_does_not_come_leaves_the_terrain() {
    let terrain = Server::start(server::terrain);
    let network = network("no-map", &terrain, &[]);
    let plain = drawn(&settings(), &network).0;
    let refusing = Server::start(|_| Reply::error(403));
    let (scene, notices) = drawn(&own_map(&refusing), &network);
    assert!(
        matches!(notices[..], [MapNotice::TerrainForMap { trouble: Some(_) }]),
        "{notices:?}"
    );
    assert!(scene.map().rgba() == plain.map().rgba());
    assert_eq!(
        scene.map_credit(),
        "Terrain: Mapterhorn. Map: © OpenStreetMap (ODbL)"
    );
    let nothing_here = Server::start(|_| Reply::error(404));
    let notices = drawn(&own_map(&nothing_here), &network).1;
    assert_eq!(notices, [MapNotice::TerrainForMap { trouble: None }]);
}

#[test]
fn an_address_that_names_no_tile_is_refused() {
    let terrain = Server::start(server::terrain);
    let network = network("address", &terrain, &[]);
    let settings = Settings {
        map: MapKind::Tiles("https://example.org/map.png".into()),
        ..settings()
    };
    let refused = Scene::new(&slad(), &settings, &network, &Job::new(|_| {}));
    assert!(matches!(refused, Err(Error::MapAddress)));
    assert!(terrain.asked().is_empty());
}

// SLAD.gpx with each elevation put through `change`; None leaves it out.
fn with_elevations(test: &str, change: impl Fn(usize, f64) -> Option<f64>) -> PathBuf {
    let text = fs::read_to_string(fixture("SLAD.gpx")).unwrap();
    let mut changed = String::new();
    for (at, part) in text.split("<ele>").enumerate() {
        let Some((elevation, rest)) = part.split_once("</ele>") else {
            changed.push_str(part);
            continue;
        };
        if let Some(elevation) = change(at, elevation.parse().unwrap()) {
            changed.push_str(&format!("<ele>{elevation:.1}</ele>"));
        }
        changed.push_str(rest);
    }
    let gpx = folder(test).join("track.gpx");
    fs::write(&gpx, changed).unwrap();
    gpx
}

#[test]
fn the_ascent_is_that_of_the_terrain_when_the_file_has_none_or_a_noisy_one() {
    let terrain = Server::start(server::terrain);
    let network = network("ascent", &terrain, &[]);
    // The ascents are those of the reference program on the same files.
    let ascent = |track: &Track| (track.ascent_m().unwrap() * 100.0).round() / 100.0;
    let (recorded, notices) = track(&fixture("SLAD.gpx"), Some(&network));
    assert_eq!(ascent(&recorded), 877.63);
    assert_eq!(notices, [Notice::SkippedSpikes { count: 4 }]);

    let without = with_elevations("no-elevation", |_, _| None);
    assert_eq!(track(&without, None).0.ascent_m(), None);
    let (from_model, notices) = track(&without, Some(&network));
    assert_eq!(ascent(&from_model), 944.07);
    assert_eq!(notices, [Notice::SkippedSpikes { count: 4 }]);

    // Ten points 6 m too high, ten points 6 m too low, and so on.
    let shaking = with_elevations("shaking", |at, elevation| {
        Some(elevation + if at / 10 % 2 == 0 { -6.0 } else { 6.0 })
    });
    let (from_model, notices) = track(&shaking, Some(&network));
    assert_eq!(ascent(&from_model), 944.07);
    assert!(
        matches!(notices[..], [_, Notice::NoisyElevation { .. }]),
        "{notices:?}"
    );

    // Without the model the file is all there is.
    let unreachable = Network {
        terrain: "http://127.0.0.1:1/{z}/{x}/{y}".into(),
        ..Network::new(folder("no-model"))
    };
    let (recorded, notices) = track(&shaking, Some(&unreachable));
    assert_eq!(ascent(&recorded), 1463.73);
    assert!(
        matches!(notices[..], [_, Notice::NoTerrainModel { .. }]),
        "{notices:?}"
    );
}
