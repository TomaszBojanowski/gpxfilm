// SPDX-License-Identifier: GPL-3.0-or-later

//! The last frame of a film and what it names, against those of the
//! reference program, the Python gpxfilm 0.2.1, drawn from the same terrain
//! and the same answers of OpenStreetMap (tests/fixtures/golden).

#![expect(clippy::unwrap_used, reason = "a panic is how a test fails")]

#[expect(
    dead_code,
    reason = "the tests of the map and of the film use the rest"
)]
mod server;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpxfilm_engine::{
    ColorBy, Error, Event, Frame, FrameSize, Halt, Job, LabelStyle, Language, Network, Notice,
    Scene, Settings, TrackOptions, read_track, rough_frame,
};
use server::{Reply, Server};

// Letters and lines have other edges than in the reference program, so the
// frames are compared by the mean colour of squares of this many pixels:
// something missing, moved or of another colour changes it a lot.
const SQUARE_PX: usize = 20;
const MOST_APART: f64 = 18.0;
// The map of the pause of the intro is sharper than in the reference
// program; a label that is missing or moved still changes a square more.
const MOST_APART_IN_PAUSE: f64 = 30.0;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

// An empty folder for the files of one test.
fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("frames")
        .join(test);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn of_size(width: u32, height: u32) -> Settings {
    Settings {
        size: FrameSize { width, height },
        language: Language::Polish,
        time_zone: Some("UTC".into()),
        ..Settings::default()
    }
}

// The scene of a track of the fixtures, and what the engine said.
fn try_scene(test: &str, track: &str, settings: &Settings) -> (Result<Scene, Error>, Vec<Notice>) {
    let terrain = Server::start(server::terrain);
    let answer = |name: &str| fs::read(fixture(&format!("osm/{name}.json"))).unwrap_or_default();
    let features = answer(track);
    // Only SLAD.gpx has answers about the region of its start.
    let (peaks, places) = (
        answer(&format!("{track}-peaks")),
        answer(&format!("{track}-places")),
    );
    let overpass = Server::start(move |asked| {
        Reply::with(if !asked.body.contains("around") {
            features.clone()
        } else if asked.body.contains("peak") {
            peaks.clone()
        } else {
            places.clone()
        })
    });
    let network = Network {
        terrain: format!("{}/{{z}}/{{x}}/{{y}}.webp", terrain.address),
        overpass: vec![overpass.address],
        nominatim: "http://127.0.0.1:1".into(),
        ..Network::new(folder(test))
    };
    let notices = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&notices);
    let job = Job::new(move |event| {
        if let Event::Notice(notice) = event {
            heard.lock().unwrap().push(notice);
        }
    });
    let gpx = fixture(&format!("{}.gpx", track.replace("slad", "SLAD")));
    let track = read_track(&gpx, &TrackOptions::default(), None, &job).unwrap();
    notices.lock().unwrap().clear();
    let scene = Scene::new(&track, settings, &network, &job);
    let notices = notices.lock().unwrap().clone();
    (scene, notices)
}

fn scene(test: &str, track: &str, settings: &Settings) -> Scene {
    let (scene, notices) = try_scene(test, track, settings);
    assert!(notices.is_empty(), "{notices:?}");
    scene.unwrap()
}

fn place_names(scene: &Scene) -> Vec<&str> {
    scene
        .places()
        .iter()
        .map(|place| place.name.as_str())
        .collect()
}

// The last frame and the names on it must be those of the reference.
fn assert_like_reference(name: &str, track: &str, settings: &Settings) {
    let scene = scene(name, track, settings);
    let report = fs::read_to_string(fixture(&format!("golden/{name}.json"))).unwrap();
    let report: serde_json::Value = serde_json::from_str(&report).unwrap();
    let places: Vec<_> = scene
        .places()
        .iter()
        .map(|place| {
            let km = (place.distance_m / 100.0).round() / 10.0;
            serde_json::json!({ "name": place.name, "km": km })
        })
        .collect();
    assert_eq!(serde_json::json!(places), report["places"], "{name}");
    assert_eq!(serde_json::json!(scene.peaks()), report["peaks"], "{name}");
    assert_eq!(
        serde_json::json!(scene.name_languages()),
        report["name_languages"],
        "{name}"
    );

    assert_alike(name, &scene.last_frame());
}

// A frame must look like one of the reference program, but for the credit at
// the bottom: here it is outlined and names the license.
fn assert_alike(name: &str, frame: &Frame) {
    assert_near(name, frame, MOST_APART);
}

fn assert_near(name: &str, frame: &Frame, most_apart: f64) {
    let reference = fs::read(fixture(&format!("golden/{name}.png"))).unwrap();
    let reference = image::load_from_memory(&reference).unwrap().into_rgba8();
    let width = frame.size().width as usize;
    let squares = |rgba: &[u8]| -> Vec<f64> {
        let across = width / SQUARE_PX;
        let mut sums = vec![0.0; across * (frame.size().height as usize / SQUARE_PX) * 3];
        for (at, pixel) in rgba.as_chunks::<4>().0.iter().enumerate() {
            let square = at / width / SQUARE_PX * across + at % width / SQUARE_PX;
            for (of, value) in pixel[..3].iter().enumerate() {
                sums[square * 3 + of] += f64::from(*value) / (SQUARE_PX * SQUARE_PX) as f64;
            }
        }
        sums
    };
    let (mut ours, theirs) = (squares(frame.rgba()), squares(reference.as_raw()));
    assert_eq!(ours.len(), theirs.len());
    let credit_px = frame.size().height as usize * 1040 / 1080;
    ours.truncate(credit_px / SQUARE_PX * (width / SQUARE_PX) * 3);
    let (place, apart) = ours
        .iter()
        .zip(&theirs)
        .map(|(ours, theirs)| (ours - theirs).abs())
        .enumerate()
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .unwrap();
    let (column, row) = (
        place / 3 % (width / SQUARE_PX),
        place / 3 / (width / SQUARE_PX),
    );
    assert!(
        apart < most_apart,
        "{name}: {apart:.1} apart at {}, {}",
        column * SQUARE_PX,
        row * SQUARE_PX
    );
}

#[test]
fn a_loop_looks_as_in_the_reference_program_in_each_label_style() {
    for (name, style) in [
        ("slad", LabelStyle::Strong),
        ("labels_plain", LabelStyle::Plain),
        ("labels_badges", LabelStyle::Badges),
    ] {
        let settings = Settings {
            label_style: style,
            ..of_size(1280, 720)
        };
        assert_like_reference(name, "slad", &settings);
    }
}

#[test]
fn what_lies_over_the_map_looks_as_in_the_reference_program() {
    let settings = Settings {
        background_names: true,
        minimap: true,
        km_markers: true,
        time_zone: Some("Europe/Rome".into()),
        name_languages: vec!["de".into()],
        ..of_size(1280, 720)
    };
    assert_like_reference("slad_overlays", "slad", &settings);
}

#[test]
fn live_counters_and_the_heart_rate_look_as_in_the_reference_program() {
    let settings = Settings {
        counters: true,
        color_by: Some(ColorBy::HeartRate),
        language: Language::English,
        ..of_size(960, 540)
    };
    assert_like_reference("tatry", "tatry", &settings);
}

#[test]
fn a_track_without_times_looks_as_in_the_reference_program() {
    let settings = Settings {
        title: Some("Śnieżka\nz Karpacza".into()),
        color_by: Some(ColorBy::Elevation),
        ..of_size(640, 360)
    };
    assert_like_reference("bez_czasu", "bez_czasu", &settings);
}

fn with_intro() -> Settings {
    Settings {
        fps: 5,
        route_duration_s: 2.0,
        intro: true,
        ..of_size(640, 360)
    }
}

#[test]
fn the_intro_looks_as_in_the_reference_program() {
    let scene = scene("intro", "slad", &with_intro());
    let moments = scene.moments();
    assert_eq!(
        moments,
        [
            ("region_all_in", 35),
            ("region_peaks", 40),
            ("intro_arrived", 60),
            ("arrival_all_in", 67),
            ("intro_last", 69),
            ("route_first", 75),
        ]
    );
    assert_eq!(scene.frame_count(), 109);
    // The whole country with its name and a ring around the start, the
    // camera on its way between two maps, and what it stops for.
    for (name, frame) in [("country", 3), ("flight", 20)] {
        assert_alike(&format!("intro-{name}"), &scene.frame(frame));
    }
    for (name, frame) in [("intro_last", 69), ("route_first", 75)] {
        assert_alike(&format!("intro-{name}"), &scene.frame(frame));
    }
    let pause = scene.frame(40);
    assert_near("intro-region_peaks", &pause, MOST_APART_IN_PAUSE);
    // Its map has more detail than in the reference program: neighbouring
    // pixels differ more.
    let detail = |rgba: &[u8]| -> u64 {
        let pairs = rgba.iter().zip(&rgba[4..]);
        pairs.map(|(a, b)| u64::from(a.abs_diff(*b))).sum()
    };
    let reference = fs::read(fixture("golden/intro-region_peaks.png")).unwrap();
    let reference = image::load_from_memory(&reference).unwrap().into_rgba8();
    let (ours, theirs) = (detail(pause.rgba()), detail(reference.as_raw()));
    assert!(ours > theirs, "{ours} and {theirs}");
    // It comes out of black and changes to the route step by step.
    let black = |frame: &Frame| frame.rgba().iter().step_by(4).all(|red| *red == 0);
    assert!(black(&scene.frame(0)) && !black(&scene.frame(1)));
    let apart = |a: u32, b: u32| -> u64 {
        let (a, b) = (scene.frame(a), scene.frame(b));
        let pairs = a.rgba().iter().zip(b.rgba());
        pairs.map(|(a, b)| u64::from(a.abs_diff(*b))).sum()
    };
    // Over the country only the ring moves.
    assert!(apart(3, 5) > 0);
    assert_eq!(apart(74, 75), 0);
    assert!(apart(70, 75) > apart(73, 75) && apart(73, 75) > 0);
}

#[test]
fn the_intro_shows_as_much_as_asked_for_as_long_as_asked() {
    let frames = |test: &str, change: &dyn Fn(&mut Settings)| {
        let mut settings = with_intro();
        change(&mut settings);
        let scene = scene(test, "slad", &settings);
        let moments: HashMap<_, _> = scene.moments().into_iter().collect();
        (scene.frame_count(), moments)
    };
    // Nothing to stop for, and nothing to come in over the route.
    let (count, moments) = frames("intro-bare", &|film| {
        (film.intro_peaks, film.intro_places) = (0, 0);
    });
    assert_eq!(count, 109 - 17 - 9);
    assert_eq!(
        moments,
        HashMap::from([("intro_last", 43), ("route_first", 49)])
    );
    // The same without data of the map.
    let (count, _) = frames("intro-no-data", &|film| film.map_features = false);
    assert_eq!(count, 109 - 17 - 9);
    // Two seconds with everything in are ten frames, over the region and
    // over the route.
    let (_, moments) = frames("intro-long", &|film| {
        film.intro_region_label_s = Some(2.0);
        film.intro_route_label_s = Some(2.0);
    });
    assert_eq!(moments["region_peaks"] - moments["region_all_in"], 9);
    assert_eq!(moments["intro_last"] - moments["arrival_all_in"], 9);
    // Peaks and places only from so near that the map of the route has it
    // all.
    let (_, moments) = frames("intro-near", &|film| film.intro_radius_km = 0.5);
    assert!(!moments.contains_key("region_peaks"));
}

#[test]
fn the_ends_of_the_route_have_what_the_settings_ask_for() {
    let last = |test: &str, elevation: bool, names: bool| {
        let settings = Settings {
            end_elevation: elevation,
            end_names: names,
            ..of_size(640, 360)
        };
        let scene = scene(test, "slad", &settings);
        let (name, off_m) = scene.start_place().unwrap();
        assert_eq!(name, "Rifugio Auronzo");
        assert!(off_m < 300.0);
        scene.last_frame().rgba().to_vec()
    };
    let both = last("ends-both", true, true);
    let bare = last("ends-bare", false, false);
    let (elevation, name) = (
        last("ends-elevation", true, false),
        last("ends-name", false, true),
    );
    let all = [&both, &bare, &elevation, &name];
    for (at, one) in all.iter().enumerate() {
        assert!(all[..at].iter().all(|other| other != one), "{at}");
    }
}

#[test]
fn a_title_of_the_user_keeps_its_date() {
    let titled = |title: &str| {
        let settings = Settings {
            title: Some(title.into()),
            ..of_size(320, 180)
        };
        scene("own-title", "slad", &settings).last_frame()
    };
    let (dated, plain) = (titled("14.06.2025 Loop"), titled("Loop"));
    assert!(dated.rgba() != plain.rgba());
}

#[test]
fn a_rough_frame_has_the_route_in_its_place() {
    let gpx = fixture("SLAD.gpx");
    let track = read_track(&gpx, &TrackOptions::default(), None, &Job::new(|_| {})).unwrap();
    let settings = of_size(640, 360);
    let rough = rough_frame(&track, settings.size, settings.color).unwrap();
    let last = scene("rough", "slad", &settings).last_frame();
    // Most of what has the colour of the route in the rough frame has it in
    // the real one, too.
    let red = |frame: &Frame| -> Vec<bool> {
        let pixels = frame.rgba().as_chunks::<4>().0.iter();
        pixels
            .map(|p| p[0] > 180 && p[1] < 90 && p[2] < 90)
            .collect()
    };
    let (rough, last) = (red(&rough), red(&last));
    let count = rough.iter().filter(|on| **on).count();
    let both = rough.iter().zip(&last).filter(|(a, b)| **a && **b).count();
    assert!(count > 500 && both * 10 > count * 8, "{both} of {count}");
}

// A film with everything on its way: a stop, photos of two places and the
// card at the end.
fn film_with_everything() -> Settings {
    Settings {
        fps: 10,
        route_duration_s: 3.0,
        photos: Some(fixture("photos")),
        photo_duration_s: 1.0,
        outro: true,
        outro_duration_s: 2.0,
        color_by: Some(ColorBy::Slope),
        ..of_size(640, 360)
    }
}

#[test]
fn stops_photos_and_the_end_look_as_in_the_reference_program() {
    let (scene, notices) = try_scene("film", "slad", &film_with_everything());
    let scene = scene.unwrap();
    // One photo by its time, one turned and with the offset of its zone,
    // one by its position, and one of another day.
    let name = "4-other-day.jpg".to_owned();
    assert_eq!(notices, [Notice::PhotoOffRoute { name }]);
    assert_eq!((scene.photo_count(), scene.photo_files()), (3, 4));
    assert_eq!(scene.stop_count(), 1);
    assert_eq!(scene.frame_count(), 158);
    let halts = [(1.8, Halt::Photos), (5.4, Halt::Photos), (7.2, Halt::Stop)];
    assert_eq!(scene.halts(), halts);
    assert!((scene.route_end_s() - 13.0).abs() < 1e-9);
    for (name, frame) in [
        ("film-photo", 26),
        ("film-photo-change", 32),
        ("film-stop", 79),
        // The first rows of numbers are in, the next ones are coming.
        ("film-outro-rows", 138),
        ("film-outro", 150),
    ] {
        assert_alike(name, &scene.frame(frame));
    }
    // The film ends in black.
    let last = scene.frame(157);
    assert!(
        last.rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel == &[0, 0, 0, 255])
    );
}

#[test]
fn photos_are_limited_and_the_clock_of_the_camera_is_corrected() {
    let count = |test: &str, change: &dyn Fn(&mut Settings)| {
        let mut settings = film_with_everything();
        change(&mut settings);
        let scene = try_scene(test, "slad", &settings).0.unwrap();
        (scene.photo_count(), scene.stop_count())
    };
    assert_eq!(count("photos-limit", &|film| film.photo_limit = 2), (2, 1));
    assert_eq!(count("photos-all", &|film| film.photo_limit = 0), (3, 1));
    // Six days back, the photo of another day is one of this track, and the
    // others are not.
    let week = -6.0 * 86_400.0;
    assert_eq!(
        count("photos-late", &|film| film.photo_offset_s = week),
        (2, 1)
    );
    assert_eq!(count("no-stops", &|film| film.stop_minutes = 0.0), (3, 0));
    assert_eq!(
        count("long-stops", &|film| film.stop_minutes = 60.0),
        (3, 0)
    );
}

// Whether the four quarters of the photo of tests/fixtures/phone have their
// colours: red and green above, blue and yellow below. The numbers in its
// file are of Display P3; these are the same colours in sRGB.
fn assert_phone_photo(frame: &Frame) {
    let quarters = [
        (290, 100, [239, 33, 17]),
        (350, 100, [0, 201, 58]),
        (290, 240, [30, 70, 217]),
        (350, 240, [233, 208, 0]),
    ];
    for (x, y, expected) in quarters {
        let shown = &frame.rgba()[(y * 640 + x) * 4..][..3];
        let apart = shown.iter().zip(expected).map(|(a, b)| a.abs_diff(b));
        assert!(apart.max() < Some(6), "{shown:?} for {expected:?}");
    }
}

#[test]
fn photos_of_a_phone_are_upright_and_in_their_colours_in_heic_and_jpeg() {
    let settings = Settings {
        photos: Some(fixture("phone")),
        ..film_with_everything()
    };
    let scene = scene("phone", "slad", &settings);
    assert_eq!((scene.photo_count(), scene.photo_files()), (2, 2));
    assert_phone_photo(&scene.frame(26));
    assert_phone_photo(&scene.frame(36));
}

#[test]
fn files_that_are_no_photos_are_left_out() {
    let photos = folder("no-photos");
    for name in ["phone.HEIC", "empty.jpg", "notes.txt"] {
        fs::write(photos.join(name), "").unwrap();
    }
    let settings = Settings {
        photos: Some(photos),
        ..of_size(640, 360)
    };
    let (scene, notices) = try_scene("unreadable", "slad", &settings);
    let off_route = ["empty.jpg", "phone.HEIC"].map(|name| Notice::PhotoOffRoute {
        name: name.to_owned(),
    });
    assert_eq!(notices, off_route);
    let scene = scene.unwrap();
    assert_eq!((scene.photo_count(), scene.photo_files()), (0, 2));
}

#[test]
fn damaged_photos_are_left_out_and_named() {
    let photos = folder("damaged-photos");
    let copied = |name: &str| {
        fs::copy(fixture("phone").join(name), photos.join(name)).unwrap();
        fs::read(photos.join(name)).unwrap()
    };
    let mut heic = copied("1-phone.heic");
    let middle = heic.len() / 2;
    heic[middle..middle + 200].fill(0);
    fs::write(photos.join("3-damaged.heic"), heic).unwrap();
    let jpeg = copied("2-phone.jpg");
    fs::write(photos.join("4-cut.jpg"), &jpeg[..jpeg.len() * 9 / 10]).unwrap();
    let settings = Settings {
        photos: Some(photos),
        ..film_with_everything()
    };
    let (scene, notices) = try_scene("damaged", "slad", &settings);
    let damaged = ["3-damaged.heic", "4-cut.jpg"].map(|name| Notice::DamagedPhoto {
        name: name.to_owned(),
    });
    assert_eq!(notices, damaged);
    let scene = scene.unwrap();
    assert_eq!((scene.photo_count(), scene.photo_files()), (2, 4));
}

#[test]
fn pictures_for_slides_have_names_in_the_language_of_the_film() {
    let scene = scene("slides", "slad", &of_size(640, 360));
    let slides = folder("slides-saved");
    scene.save_slides(&slides).unwrap();
    let mut names: Vec<_> = fs::read_dir(&slides)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names.len(), scene.places().len() + 2);
    assert_eq!(names[0], "00-mapa.png");
    assert_eq!(names[1], "01-cappella-degli-alpini.png");
    assert_eq!(names[names.len() - 1], "99-meta.png");
}

#[test]
fn places_are_renamed_skipped_and_limited() {
    let all = scene("places-all", "slad", &of_size(640, 360));
    let kept = place_names(&all);
    assert!(kept.contains(&"Rifugio Lavaredo") && kept.contains(&"Malga Langalm"));
    let settings = Settings {
        renamed: vec![("Rifugio Lavaredo".into(), "Schronisko".into())],
        // The case of the letters does not matter.
        skipped: vec!["langalm".into()],
        peaks: 1,
        ..of_size(640, 360)
    };
    let changed = scene("places-changed", "slad", &settings);
    let names = place_names(&changed);
    assert!(names.contains(&"Schronisko") && !names.contains(&"Rifugio Lavaredo"));
    assert!(!names.contains(&"Malga Langalm"));
    assert_eq!(changed.peaks(), ["Cima Grande di Lavaredo"]);
    let none = Settings {
        places: 0,
        peaks: 0,
        ..of_size(640, 360)
    };
    let none = scene("places-none", "slad", &none);
    assert!(none.places().is_empty() && none.peaks().is_empty());
}

#[test]
fn own_labels_come_first_and_their_bad_lines_are_told() {
    let labels = folder("own-labels-file").join("labels.txt");
    let text = "# my labels\n\n3.2 km Bench\n08:30 Half past eight\nno place at all\n";
    fs::write(&labels, text).unwrap();
    let settings = Settings {
        label_file: Some(labels),
        places: 0,
        ..of_size(1280, 720)
    };
    let (scene, notices) = try_scene("own-labels", "slad", &settings);
    let scene = scene.unwrap();
    // The track starts at 07:12 UTC.
    assert_eq!(place_names(&scene), ["Bench", "Half past eight"]);
    assert!((scene.places()[0].distance_m - 3200.0).abs() < 20.0);
    let line = "no place at all".to_owned();
    assert_eq!(notices, [Notice::UnreadableLabel { line }]);
}

#[test]
fn a_track_with_nothing_to_color_by_keeps_one_color() {
    // SLAD.gpx has no heart rate.
    let plain = scene("one-color", "slad", &of_size(640, 360));
    let settings = Settings {
        color_by: Some(ColorBy::HeartRate),
        ..of_size(640, 360)
    };
    let (by_heart_rate, notices) = try_scene("no-heart-rate", "slad", &settings);
    assert_eq!(notices, [Notice::NothingToColorBy]);
    let frame = by_heart_rate.unwrap().last_frame();
    assert!(frame.rgba() == plain.last_frame().rgba());
}

#[test]
fn the_sun_lights_the_map_from_where_it_stood() {
    let settings = Settings {
        sunlight: true,
        ..of_size(640, 360)
    };
    let sunny = scene("sunlight", "slad", &settings);
    let usual = scene("usual-light", "slad", &of_size(640, 360));
    assert!(sunny.map().rgba() != usual.map().rgba());
}

#[test]
fn settings_that_cannot_be_drawn_are_refused() {
    let refused = |settings: Settings| try_scene("refused", "slad", &settings).0.err().unwrap();
    let not_a_picture = fixture("SLAD.gpx");
    let size = of_size(640, 360);
    assert!(matches!(refused(of_size(640, 640)), Error::FrameAspect));
    assert!(matches!(
        refused(Settings {
            label_size: 2.1,
            ..size.clone()
        }),
        Error::LabelSize
    ));
    assert!(matches!(
        refused(Settings {
            time_zone: Some("Europe/Nowhere".into()),
            ..size.clone()
        }),
        Error::TimeZone { .. }
    ));
    assert!(matches!(
        refused(Settings {
            font: Some(not_a_picture.clone()),
            ..size.clone()
        }),
        Error::Typeface { .. }
    ));
    assert!(matches!(
        refused(Settings {
            logo: Some(not_a_picture),
            ..size
        }),
        Error::Logo { .. }
    ));
}
