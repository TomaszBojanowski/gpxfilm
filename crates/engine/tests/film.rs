// SPDX-License-Identifier: GPL-3.0-or-later

//! The engine through its public interface: from a GPX file to frames and
//! to a film, with a stand-in for ffmpeg and a server on this computer
//! that gives flat ground for the map.

#![expect(clippy::unwrap_used, reason = "a panic is how a test fails")]

#[expect(dead_code, reason = "the tests of the map use the rest")]
mod server;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use gpxfilm_engine::{
    Codec, Encoder, Encoding, Error, Event, Frame, FrameSize, Job, Network, Scene, Settings, Stage,
    Track, TrackOptions, export, export_through, read_track,
};

use server::Server;

const ROUTE_RGBA: [u8; 4] = [0xE5, 0x20, 0x2E, 0xFF];
const SIZE: FrameSize = FrameSize {
    width: 480,
    height: 270,
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

// A film of 5 frames a second: 1 s still, 2 s of drawing, 3 s still.
fn short_film() -> Settings {
    Settings {
        size: SIZE,
        fps: 5,
        route_duration_s: 2.0,
        map_features: false,
        ..Settings::default()
    }
}

fn track(gpx: &Path) -> Track {
    read_track(gpx, &TrackOptions::default(), None, &Job::new(|_| {})).unwrap()
}

// The scene of a film on flat ground.
fn scene_of(track: &Track, settings: &Settings) -> Result<Scene, Error> {
    static CACHES: AtomicU32 = AtomicU32::new(0);
    let terrain = Server::start(server::plain);
    let cache = CACHES.fetch_add(1, Ordering::Relaxed);
    let network = Network {
        terrain: format!("{}/{{z}}/{{x}}/{{y}}", terrain.address),
        overpass: Vec::new(),
        ..Network::new(folder(&format!("film-cache-{cache}")))
    };
    Scene::new(track, settings, &network, &Job::new(|_| {}))
}

fn scene(settings: &Settings) -> Scene {
    scene_of(&track(&fixture("gpx/plain.gpx")), settings).unwrap()
}

// Where the map has the colour of the route: (x, y) of each such pixel.
// The left of the frame has the title and the profile.
fn route_pixels(frame: &Frame) -> Vec<(u32, u32)> {
    let width = frame.size().width;
    frame
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(0..)
        .filter(|(pixel, _)| **pixel == ROUTE_RGBA)
        .map(|(_, at)| (at % width, at / width))
        .filter(|(x, _)| *x > width * 7 / 20)
        .collect()
}

// An empty folder for the files of one test.
fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(&folder).unwrap();
    folder
}

// A program that stands in for ffmpeg: a script of tests/ffmpeg. The
// scripts are files of the repository, not written by the tests: a program
// written while another test starts a process cannot be run (ETXTBSY).
fn stand_in(script: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/ffmpeg")
        .join(script)
}

// The encoder the stand-in has for `encoding`.
fn encoder(script: &str, encoding: &Encoding) -> Encoder {
    Encoder::find(encoding, &stand_in(script), &Job::new(|_| {})).unwrap()
}

fn files(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn settings_out_of_range_are_refused() {
    let track = track(&fixture("gpx/plain.gpx"));
    for (width, height) in [
        (481, 270),
        (480, 271),
        (0, 270),
        (480, 0),
        (8194, 270),
        (480, 8194),
    ] {
        let size = FrameSize { width, height };
        let refused = scene_of(
            &track,
            &Settings {
                size,
                ..short_film()
            },
        );
        assert!(
            matches!(refused, Err(Error::FrameSize { .. })),
            "{width}x{height}"
        );
    }
    assert!(matches!(
        scene_of(
            &track,
            &Settings {
                fps: 0,
                ..short_film()
            }
        ),
        Err(Error::FrameRate)
    ));
    let no_time = Settings {
        route_duration_s: 0.0,
        ..short_film()
    };
    assert!(matches!(
        scene_of(&track, &no_time),
        Err(Error::RouteDuration)
    ));
    let refused = |change: &dyn Fn(&mut Settings)| {
        let mut settings = short_film();
        change(&mut settings);
        scene_of(&track, &settings).err()
    };
    for seconds in [0.0, f64::NAN] {
        let error = refused(&|film| film.intro_duration_s = seconds);
        assert!(matches!(error, Some(Error::IntroDuration)));
    }
    for radius_km in [0.0, 100.5, f64::NAN] {
        let error = refused(&|film| film.intro_radius_km = radius_km);
        assert!(matches!(error, Some(Error::IntroRadius)));
    }
    for seconds in [0.4, 20.5] {
        for change in [
            (|film, seconds| film.intro_region_label_s = seconds) as fn(&mut Settings, _),
            |film, seconds| film.intro_route_label_s = seconds,
        ] {
            let error = refused(&|film| change(film, Some(seconds)));
            assert!(matches!(error, Some(Error::IntroLabelDuration)));
        }
    }
}

// A track from one place to another, as a GPX file.
fn line(test: &str, (from, to): ((f64, f64), (f64, f64))) -> Track {
    let gpx = folder(test).join("line.gpx");
    let points: String = (0..=100)
        .map(|step| {
            let at = |from: f64, to: f64| from + (to - from) * f64::from(step) / 100.0;
            let (latitude, longitude) = (at(from.0, to.0), at(from.1, to.1));
            format!(r#"<trkpt lat="{latitude}" lon="{longitude}"/>"#)
        })
        .collect();
    let text = format!(r#"<gpx version="1.1"><trk><trkseg>{points}</trkseg></trk></gpx>"#);
    fs::write(&gpx, text).unwrap();
    track(&gpx)
}

#[test]
fn the_camera_flies_only_to_a_small_part_of_a_country() {
    let with_intro = Settings {
        intro: true,
        ..short_film()
    };
    // Along all of Liechtenstein, along a kilometre of it, and on the
    // middle of the Baltic, which belongs to no country.
    let whole = line("whole-country", ((47.07, 9.52), (47.25, 9.53)));
    let part = line("part-of-country", ((47.14, 9.52), (47.15, 9.52)));
    let sea = line("open-sea", ((58.5, 20.2), (58.51, 20.2)));
    let film = |track: &Track| scene_of(track, &with_intro).unwrap();
    assert_eq!(film(&whole).frame_count(), 30);
    assert_eq!(film(&whole).moments(), [("route_first", 0)]);
    // 2.4 s of the country, 6.5 s of flight and 1 s of dissolve; then
    // 0.4 s of the map in place of 1 s.
    let intro = 12 + 32 + 5;
    assert_eq!(film(&part).frame_count(), intro + 27);
    let sea = film(&sea);
    assert_eq!(sea.frame_count(), intro + 27);
    // The camera is far over the sea at first, and the mark of the start
    // is there all the way.
    let mark = |frame: u32| route_pixels(&sea.frame(frame)).len();
    assert!(mark(5) > 0 && mark(30) > 0);
}

#[test]
fn the_film_stands_still_before_and_after_the_route_is_drawn() {
    let scene = scene(&short_film());
    assert_eq!(scene.frame_count(), 30);
    let drawn: Vec<_> = (0..30)
        .map(|index| route_pixels(&scene.frame(index)).len())
        .collect();
    // The first second is the empty map, the last three seconds have the
    // whole route, and in between the line only grows.
    for index in 0..=5 {
        let frame = scene.frame(index);
        // Half a second out of black, and then it stands still.
        let still = if index < 3 { index } else { 3 };
        assert!(
            frame.rgba() == scene.frame(still).rgba(),
            "frame {index} moves"
        );
        let light = |frame: &Frame| frame.rgba().iter().map(|v| u64::from(*v)).sum::<u64>();
        assert_eq!(
            light(&frame) < light(&scene.frame(4)),
            index < 3,
            "frame {index}"
        );
    }
    assert!(
        drawn[5..15].windows(2).all(|pair| pair[0] < pair[1]),
        "{drawn:?}"
    );
    assert!(
        drawn[15..].iter().all(|&pixels| pixels == drawn[29]),
        "{drawn:?}"
    );
    assert_eq!(route_pixels(&scene.last_frame()).len(), drawn[29]);
}

// The smallest box around the route in the frame with the whole route, in
// design units (the frame is 1920 of them wide): left, top, right, bottom.
fn route_box(gpx: &Path) -> [f64; 4] {
    let pixels = route_pixels(&scene_of(&track(gpx), &short_film()).unwrap().last_frame());
    let units = |pixel: u32| f64::from(pixel) * 1920.0 / f64::from(SIZE.width);
    let (across, down) = (|p: &(u32, u32)| p.0, |p: &(u32, u32)| p.1);
    [
        units(pixels.iter().map(across).min().unwrap()),
        units(pixels.iter().map(down).min().unwrap()),
        units(pixels.iter().map(across).max().unwrap()),
        units(pixels.iter().map(down).max().unwrap()),
    ]
}

#[test]
fn the_line_starts_and_stops_gently_and_keeps_a_steady_pace() {
    // 50 frames a second and 2 s of drawing: frame 50 + n has n hundredths
    // of the drawing time behind it. plain.gpx is a straight line, so how
    // far across and down the frame the line reaches says how much of it is
    // drawn.
    let settings = Settings {
        size: FrameSize {
            width: 960,
            height: 540,
        },
        fps: 50,
        route_duration_s: 2.0,
        ..short_film()
    };
    let scene = scene(&settings);
    let reach = |frame: u32| {
        let pixels = route_pixels(&scene.frame(frame));
        let span = |of: fn(&(u32, u32)) -> u32| {
            pixels.iter().map(of).max().unwrap() - pixels.iter().map(of).min().unwrap()
        };
        f64::from(span(|pixel| pixel.0) + span(|pixel| pixel.1))
    };
    let grown = |from: u32, to: u32| reach(to) - reach(from);
    // The line speeds up in the first 8 hundredths of the time and slows
    // down in the last 8. In between it keeps one pace, a little above the
    // average: after 8 hundredths it has 4.35 hundredths of the route, and
    // the middle of the time is the middle of the route.
    let steady = grown(58, 100);
    assert!(
        (grown(100, 142) / steady - 1.0).abs() < 0.02,
        "the second half of the steady part"
    );
    assert!(
        (grown(79, 100) / steady - 0.5).abs() < 0.02,
        "the pace within the steady part"
    );
    assert!(
        (grown(54, 58) / steady - 0.0714).abs() < 0.01,
        "the second half of speeding up"
    );
    assert!(
        (grown(142, 150) / steady - 0.0953).abs() < 0.01,
        "slowing down"
    );
    assert!(
        (grown(146, 150) / steady - 0.0238).abs() < 0.01,
        "the second half of slowing down"
    );
    assert!(
        (steady / grown(58, 150) - 0.4773).abs() < 0.01,
        "the middle of the time"
    );
}

// A GPX file in `folder` with a track through the given latitudes and
// longitudes.
fn gpx_through(folder: &Path, positions: &[(f64, f64)]) -> PathBuf {
    let points: String = positions
        .iter()
        .map(|(lat, lon)| format!(r#"<trkpt lat="{lat}" lon="{lon}"/>"#))
        .collect();
    let gpx = folder.join("track.gpx");
    fs::write(
        &gpx,
        format!("<gpx><trk><trkseg>{points}</trkseg></trk></gpx>"),
    )
    .unwrap();
    gpx
}

// The marks at the ends of the line reach this far, with a pixel of the
// small test frame.
const EDGE_UNITS: f64 = 18.0;

#[test]
fn a_long_route_fills_its_part_of_the_frame() {
    // The part for the route is 790 to 1800 across and 130 to 950 down.
    // The loop of SLAD.gpx is several kilometres wide: it takes the whole
    // height, in the middle of the width.
    let [left, top, right, bottom] = route_box(&fixture("SLAD.gpx"));
    assert!(
        (top - 130.0).abs() < EDGE_UNITS && (bottom - 950.0).abs() < EDGE_UNITS,
        "{top} to {bottom}"
    );
    assert!(left > 790.0 && right < 1800.0, "{left} to {right}");
    assert!(
        ((left + right) / 2.0 - 1295.0).abs() < EDGE_UNITS,
        "{left} to {right}"
    );
}

#[test]
fn a_wide_route_fills_the_width_of_its_part() {
    // Two points on one latitude, some 20 km apart: a level line from the
    // left edge of the part for the route to its right edge, half way down.
    let folder = folder("wide");
    let gpx = gpx_through(&folder, &[(49.5, 20.0), (49.5, 20.3)]);
    let [left, top, right, bottom] = route_box(&gpx);
    assert!(
        (left - 790.0).abs() < EDGE_UNITS && (right - 1800.0).abs() < EDGE_UNITS,
        "{left} to {right}"
    );
    assert!(
        ((top + bottom) / 2.0 - 540.0).abs() < EDGE_UNITS,
        "{top} to {bottom}"
    );
}

#[test]
fn a_short_route_is_not_blown_up() {
    // plain.gpx goes 0.0044 degrees north, about 490 m; at the largest
    // scale, 1.2 units for a metre, that is 588 units around the middle
    // of the part for the route.
    let [left, top, right, bottom] = route_box(&fixture("gpx/plain.gpx"));
    assert!(
        (bottom - top - 588.0).abs() < 2.0 * EDGE_UNITS,
        "{top} to {bottom}"
    );
    assert!(
        ((top + bottom) / 2.0 - 540.0).abs() < EDGE_UNITS,
        "{top} to {bottom}"
    );
    assert!(
        ((left + right) / 2.0 - 1295.0).abs() < EDGE_UNITS,
        "{left} to {right}"
    );
}

#[test]
fn north_is_up_and_east_is_right() {
    // plain.gpx starts in the south-west and ends in the north-east: the
    // line starts at the bottom left.
    let scene = scene(&short_film());
    let early = route_pixels(&scene.frame(7));
    let whole = route_pixels(&scene.last_frame());
    let middle = |pixels: &[(u32, u32)]| {
        let count = pixels.len() as f64;
        let sum = |of: fn(&(u32, u32)) -> u32| {
            pixels.iter().map(|p| f64::from(of(p))).sum::<f64>() / count
        };
        (sum(|p| p.0), sum(|p| p.1))
    };
    let ((early_x, early_y), (whole_x, whole_y)) = (middle(&early), middle(&whole));
    assert!(
        early_x < whole_x && early_y > whole_y,
        "early ({early_x}, {early_y}), whole ({whole_x}, {whole_y})"
    );
}

#[test]
fn the_film_gets_every_frame_and_its_name_only_when_whole() {
    let folder = folder("whole");
    let encoder = encoder(
        "records.sh",
        &Encoding {
            crf: 21,
            ..Encoding::default()
        },
    );
    let film = folder.join("film.mp4");
    fs::write(&film, "the film from before").unwrap();
    let (said, heard) = mpsc::channel();
    let job = Job::new(move |event| {
        if let Event::Progress(progress) = event {
            said.send(progress).unwrap();
        }
    });
    let scene = scene(&short_film());
    export(&scene, &encoder, None, &film, &job).unwrap();

    assert_eq!(fs::read_to_string(&film).unwrap(), "film\n");
    let frames = fs::read(folder.join("film.part.mp4.frames")).unwrap();
    let frames: Vec<&[u8]> = frames.chunks(480 * 270 * 4).collect();
    assert_eq!(frames.len(), 30);
    // The frame at each time of the film is the one the film has there.
    for (index, frame) in frames.iter().enumerate() {
        let at_s = index as f64 / 5.0;
        assert!(scene.frame_at(at_s).rgba() == *frame, "frame {index}");
    }
    let while_writing = fs::read_to_string(folder.join("film.part.mp4.files")).unwrap();
    assert!(
        while_writing.lines().any(|name| name == "film.mp4"),
        "the old film was gone: {while_writing}"
    );
    let args = fs::read_to_string(folder.join("film.part.mp4.args")).unwrap();
    let args: Vec<_> = args.lines().collect();
    for expected in [
        ["-s", "480x270"],
        ["-r", "5"],
        ["-crf", "21"],
        ["-pix_fmt", "rgba"],
        ["-c:v", "libx264"],
    ] {
        assert!(
            args.windows(2).any(|pair| pair == expected),
            "{expected:?} is not in {args:?}"
        );
    }
    assert!(
        args.iter()
            .any(|arg| arg.ends_with("setparams=color_primaries=bt709:color_trc=bt709")),
        "{args:?}"
    );
    let mut progress: Vec<_> = heard.try_iter().collect();
    assert_eq!(progress.pop().map(|end| end.stage), Some(Stage::Saving));
    assert_eq!(
        progress.last().map(|last| (last.done, last.total)),
        Some((30, 30))
    );
    assert!(progress.windows(2).all(|pair| pair[0].done < pair[1].done));
    assert!(!folder.join("film.part.mp4").exists());
}

#[cfg(unix)]
#[test]
fn a_film_made_elsewhere_needs_no_room_next_to_its_file() {
    use std::os::unix::fs::PermissionsExt;

    let (given, own) = (folder("given"), folder("own"));
    let encoder = encoder("records.sh", &Encoding::default());
    let film = given.join("film.mp4");
    fs::write(&film, "the film from before").unwrap();
    // As the folder a sandbox shows for one chosen file.
    fs::set_permissions(&given, fs::Permissions::from_mode(0o555)).unwrap();
    let scene = scene(&short_film());
    let make = |output: &Path| {
        let folder = own.join("unfinished");
        export_through(&folder, &scene, &encoder, None, output, &Job::new(|_| {}))
    };
    let made = make(&film);
    // Before anything can fail, so that the next run can clear the folder.
    fs::set_permissions(&given, fs::Permissions::from_mode(0o755)).unwrap();
    made.unwrap();
    assert_eq!(fs::read_to_string(&film).unwrap(), "film\n");

    let nowhere = given.join("no such folder/film.mp4");
    let failed = make(&nowhere);
    assert!(
        matches!(&failed, Err(Error::WriteFile { path, .. }) if *path == nowhere),
        "{failed:?}"
    );
    assert!(!own.join("unfinished/film.mp4").exists());
}

#[test]
fn a_failed_ffmpeg_leaves_the_old_film_and_says_why() {
    let folder = folder("failed");
    let encoder = encoder("fails.sh", &Encoding::default());
    let film = folder.join("film.mp4");
    fs::write(&film, "the film from before").unwrap();
    let failed = export(
        &scene(&short_film()),
        &encoder,
        None,
        &film,
        &Job::new(|_| {}),
    );
    assert!(
        matches!(&failed, Err(Error::Ffmpeg { message }) if message == "Unknown encoder 'libx264'"),
        "{failed:?}"
    );
    assert_eq!(fs::read_to_string(&film).unwrap(), "the film from before");
    assert_eq!(files(&folder), ["film.mp4"]);
}

#[test]
fn an_ffmpeg_that_ends_without_a_word_is_still_an_error_with_a_reason() {
    let folder = folder("silent");
    let encoder = encoder("silent.sh", &Encoding::default());
    let failed = export(
        &scene(&short_film()),
        &encoder,
        None,
        &folder.join("film.mp4"),
        &Job::new(|_| {}),
    );
    assert!(
        matches!(&failed, Err(Error::Ffmpeg { message }) if !message.is_empty()),
        "{failed:?}"
    );
    assert_eq!(files(&folder), [] as [&str; 0]);
}

#[test]
fn the_encoder_is_looked_for_before_the_film_is_made() {
    let find = |script: &str, encoding: Encoding| {
        Encoder::find(&encoding, &stand_in(script), &Job::new(|_| {}))
    };
    let none = Encoding::default();
    let missing = find("no-ffmpeg-here", none.clone());
    assert!(
        matches!(&missing, Err(Error::StartFfmpeg { program, .. }) if program.ends_with("no-ffmpeg-here")),
        "{missing:?}"
    );
    let hevc = Encoding {
        codec: Some(Codec::Hevc),
        ..none.clone()
    };
    assert_eq!(find("records.sh", none.clone()).unwrap().name(), "libx264");
    assert_eq!(find("records.sh", hevc.clone()).unwrap().name(), "libx265");
    // This one has no encoder for HEVC, and only OpenH264 for H.264.
    assert_eq!(find("slow.sh", none.clone()).unwrap().name(), "libopenh264");
    assert!(matches!(
        find("slow.sh", hevc.clone()),
        Err(Error::NoEncoder { codec: Codec::Hevc })
    ));
    let named = |encoder: &str, encoding: Encoding| Encoding {
        encoder: Some(encoder.into()),
        ..encoding
    };
    // The name of an encoder decides the codec.
    let by_name = find("records.sh", named("libx265", none.clone()));
    assert_eq!(by_name.unwrap().name(), "libx265");
    for other in ["libx264", "libsvtav1"] {
        assert!(matches!(
            find("records.sh", named(other, hevc.clone())),
            Err(Error::EncoderOfOtherCodec { .. })
        ));
    }
    assert!(matches!(
        find("records.sh", named("libx266", none.clone())),
        Err(Error::NoSuchEncoder { .. })
    ));
    // The stand-in lists encoders of a graphics card and fails with them.
    let hardware = Encoding {
        hardware: true,
        ..none
    };
    assert!(matches!(
        find("fails.sh", hardware),
        Err(Error::NoHardware { message }) if message == "No VA display found"
    ));
}

// The arguments ffmpeg gets for a film made with `encoding`.
fn arguments(test: &str, encoding: &Encoding, music: Option<&Path>) -> Vec<String> {
    let folder = folder(test);
    let encoder = encoder("records.sh", encoding);
    let film = folder.join("film.mp4");
    let scene = scene(&short_film());
    export(&scene, &encoder, music, &film, &Job::new(|_| {})).unwrap();
    let arguments = fs::read_to_string(folder.join("film.part.mp4.args")).unwrap();
    arguments.lines().map(str::to_owned).collect()
}

fn assert_has(arguments: &[String], expected: &[[&str; 2]]) {
    for pair in expected {
        assert!(
            arguments.windows(2).any(|given| given == pair),
            "{pair:?} is not in {arguments:?}"
        );
    }
}

#[test]
fn each_encoder_gets_the_quality_on_its_own_scale() {
    let with = |encoder: &str| Encoding {
        encoder: Some(encoder.into()),
        crf: 16,
        ..Encoding::default()
    };
    let x265 = arguments("x265", &with("libx265"), None);
    assert_has(&x265, &[["-crf", "20"], ["-tag:v", "hvc1"]]);
    // 480x270 at 5 frames a second, 0.09 bits a pixel.
    let openh264 = arguments("openh264", &with("libopenh264"), None);
    assert_has(
        &openh264,
        &[["-b:v", "58320"], ["-qmin", "12"], ["-qmax", "18"]],
    );
    // Six steps worse, half the bits.
    let coarser = Encoding {
        crf: 22,
        ..with("libopenh264")
    };
    let openh264 = arguments("openh264-22", &coarser, None);
    assert_has(&openh264, &[["-b:v", "29160"], ["-qmax", "24"]]);
    let vaapi = arguments("vaapi", &with("hevc_vaapi"), None);
    assert_has(
        &vaapi,
        &[["-rc_mode", "CQP"], ["-qp", "20"], ["-tag:v", "hvc1"]],
    );
    assert!(vaapi.iter().any(|filter| filter.ends_with("hwupload")));
    let vaapi = arguments("vaapi-h264", &with("h264_vaapi"), None);
    assert_has(&vaapi, &[["-qp", "17"]]);
    let av1 = arguments("av1", &with("libsvtav1"), None);
    assert_has(&av1, &[["-preset", "7"], ["-crf", "28"]]);
    // One the program does not know gets no quality.
    let other = arguments("other", &with("libaom-av1"), None);
    assert_has(&other, &[["-c:v", "libaom-av1"]]);
    assert!(!other.iter().any(|argument| argument == "-crf"));
}

#[test]
fn music_plays_until_the_film_ends_and_fades() {
    let music = Path::new("/music/walk.mp3");
    let with_music = arguments("music", &Encoding::default(), Some(music));
    assert_has(
        &with_music,
        &[
            ["-stream_loop", "-1"],
            ["-i", "/music/walk.mp3"],
            ["-c:a", "aac"],
            ["-af", "afade=t=in:d=1.5,afade=t=out:st=3.00:d=3"],
            ["-t", "6.000"],
        ],
    );
}

#[test]
fn a_stopped_film_leaves_no_file() {
    let folder = folder("stopped");
    let encoder = encoder("slow.sh", &Encoding::default());
    let film = folder.join("film.mp4");
    // Long enough that it cannot be done before it is stopped.
    let long = scene(&Settings {
        route_duration_s: 600.0,
        ..short_film()
    });
    let (said, heard) = mpsc::channel();
    let job = Job::new(move |event| {
        if let Event::Progress(progress) = event {
            said.send(progress).unwrap();
        }
    });
    let stopped = std::thread::scope(|threads| {
        let export = threads.spawn(|| export(&long, &encoder, None, &film, &job));
        let first = heard.recv().unwrap();
        assert!(first.done < first.total);
        job.cancel();
        export.join().unwrap()
    });
    assert!(matches!(stopped, Err(Error::Cancelled)), "{stopped:?}");
    // Time for an encoder that was not ended to write its note.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(files(&folder), [] as [&str; 0]);
}
