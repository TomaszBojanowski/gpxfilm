// SPDX-License-Identifier: GPL-3.0-or-later

//! The command as a user runs it, with the real ffmpeg and ffprobe, and
//! with no network: the terrain model comes from the tiles of the fixtures.

#![expect(clippy::unwrap_used, reason = "a panic is how a test fails")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

fn gpxfilm(args: &[&str], folder: &Path) -> Output {
    command(args, folder).output().unwrap()
}

fn command(args: &[&str], folder: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_gpxfilm-cli"));
    command
        .args(args)
        .current_dir(folder)
        .env("GPXFILM_CACHE_DIR", fixture("cache"))
        .env("LANGUAGE", "en")
        // A proxy that does not answer: whatever asks the network fails.
        .env("ALL_PROXY", "http://127.0.0.1:1");
    command
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .canonicalize()
        .unwrap()
        .join(name)
}

// The track whose terrain is in the fixtures.
fn slad_gpx() -> String {
    fixture("SLAD.gpx").to_str().unwrap().to_owned()
}

// SLAD.gpx changed by `change`, in the folder of the test.
fn changed(folder: &Path, change: impl Fn(&str) -> String) {
    let text = fs::read_to_string(slad_gpx()).unwrap();
    fs::write(folder.join("track.gpx"), change(&text)).unwrap();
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

// What ffprobe says about the picture of a film: `key=value` lines.
fn probe(film: &Path) -> Vec<String> {
    let entries = "stream=codec_name,codec_tag_string,profile,pix_fmt,width,height,r_frame_rate,nb_read_frames,\
                   color_range,color_space,color_transfer,color_primaries";
    let probed = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            entries,
        ])
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(film)
        .output()
        .unwrap();
    assert!(
        probed.status.success(),
        "{}",
        String::from_utf8_lossy(&probed.stderr)
    );
    String::from_utf8(probed.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn version_names_the_command_and_its_version() {
    let ran = gpxfilm(&["--version"], Path::new("."));
    assert!(ran.status.success());
    assert_eq!(
        String::from_utf8(ran.stdout).unwrap(),
        format!("gpxfilm-cli {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn a_film_has_its_frames_and_names_its_colours() {
    let folder = folder("film");
    let ran = gpxfilm(
        &[
            &slad_gpx(),
            "--no-osm",
            "-o",
            "film.mp4",
            "--size",
            "320x180",
            "--fps",
            "10",
            "--route-duration",
            "1",
        ],
        &folder,
    );
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "film.mp4\n");
    let film = probe(&folder.join("film.mp4"));
    // 1 s still, 1 s of drawing, 1.4 s at the stop and 3 s still, at 10
    // frames a second.
    for expected in [
        "codec_name=h264",
        "pix_fmt=yuv420p",
        "width=320",
        "height=180",
        "r_frame_rate=10/1",
        "nb_read_frames=64",
        "color_range=tv",
        "color_space=bt709",
        "color_transfer=bt709",
        "color_primaries=bt709",
    ] {
        assert!(
            film.iter().any(|line| line == expected),
            "{expected} is not in {film:?}"
        );
    }
    assert!(!folder.join("film.part.mp4").exists());
}

#[test]
fn frame_only_writes_a_picture_and_no_film() {
    let folder = folder("frame");
    let ran = gpxfilm(
        &[
            &slad_gpx(),
            "--no-osm",
            "--frame-only",
            "frame.png",
            "--size",
            "320x180",
        ],
        &folder,
    );
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(
        fs::read(folder.join("frame.png"))
            .unwrap()
            .starts_with(PNG_SIGNATURE)
    );
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn a_file_that_is_not_a_track_is_an_error_with_its_name() {
    let folder = folder("no-track");
    fs::write(folder.join("notes.gpx"), "<gpx></gpx>").unwrap();
    let ran = gpxfilm(&["notes.gpx"], &folder);
    assert_eq!(ran.status.code(), Some(1));
    let said = String::from_utf8(ran.stderr).unwrap();
    assert!(
        said.contains("notes.gpx") && said.contains("The file has no route."),
        "{said}"
    );
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn a_size_that_is_not_two_numbers_is_refused() {
    let ran = gpxfilm(&[&slad_gpx(), "--size", "4K"], Path::new("."));
    assert_eq!(ran.status.code(), Some(2));
    assert!(
        String::from_utf8(ran.stderr)
            .unwrap()
            .contains("WIDTHxHEIGHT")
    );
}

// What the command prints and the report it writes, with no film.
fn reported(folder: &Path, args: &[&str]) -> (String, String) {
    let common = [
        "--no-osm",
        "--size",
        "320x180",
        "--report",
        "report.json",
        "--frame-only",
        "frame.png",
    ];
    let ran = gpxfilm(&[&common, args].concat(), folder);
    let said = String::from_utf8(ran.stderr).unwrap();
    assert!(ran.status.success(), "{said}");
    (
        said,
        fs::read_to_string(folder.join("report.json")).unwrap(),
    )
}

fn assert_has(report: &str, expected: &[&str]) {
    for expected in expected {
        assert!(report.contains(expected), "{expected} is not in {report}");
    }
}

#[test]
fn a_hevc_film_has_the_tag_of_apple_devices_and_the_music() {
    let folder = folder("hevc");
    let music = Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=d=1",
            "a.mp3",
        ])
        .current_dir(&folder)
        .status();
    assert!(music.unwrap().success());
    let args = [
        "--no-osm", "--codec", "hevc", "--music", "a.mp3", "-o", "film.mp4",
    ];
    let short = ["--size", "320x180", "--fps", "10", "--route-duration", "1"];
    let gpx = slad_gpx();
    let ran = gpxfilm(&[&[gpx.as_str()], &args[..], &short].concat(), &folder);
    let said = String::from_utf8(ran.stderr).unwrap();
    assert!(ran.status.success(), "{said}");
    let film = probe(&folder.join("film.mp4"));
    for expected in [
        "codec_name=hevc",
        "codec_tag_string=hvc1",
        "pix_fmt=yuv420p",
        "color_primaries=bt709",
    ] {
        assert!(film.iter().any(|line| line == expected), "{film:?}");
    }
    let sound = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "a:0", "-show_entries"])
        .args(["stream=codec_name", "-of", "csv=p=0", "film.mp4"])
        .current_dir(&folder)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(sound.stdout).unwrap(), "aac\n");
}

#[test]
fn a_draft_is_small_and_pictures_are_written_next_to_the_film() {
    let folder = folder("draft");
    let gpx = slad_gpx();
    let args = [
        gpx.as_str(),
        "--no-osm",
        "--draft",
        "--route-duration",
        "0.5",
        "--stop-minutes",
        "0",
        "--slides",
        "slides",
        "--frame",
        "last.png",
        "-o",
        "film.mp4",
    ];
    let ran = gpxfilm(&args, &folder);
    let said = String::from_utf8(ran.stderr).unwrap();
    assert!(ran.status.success(), "{said}");
    let film = probe(&folder.join("film.mp4"));
    for expected in ["width=1280", "height=720", "r_frame_rate=30/1"] {
        assert!(film.iter().any(|line| line == expected), "{film:?}");
    }
    assert!(folder.join("last.png").exists());
    assert!(folder.join("slides/00-map.png").exists());
}

#[cfg(unix)]
#[test]
fn ctrl_c_stops_the_film_and_leaves_no_file() {
    let folder = folder("ctrl-c");
    let gpx = slad_gpx();
    let mut command = command(
        &[
            &gpx,
            "--no-osm",
            "--size",
            "640x360",
            "--route-duration",
            "3000",
            "-o",
            "film.mp4",
        ],
        &folder,
    );
    let running = command.stderr(Stdio::piped()).spawn().unwrap();
    let unfinished = folder.join("film.part.mp4");
    let started = Instant::now();
    while !unfinished.exists() {
        assert!(started.elapsed() < Duration::from_secs(30), "no film");
        thread::sleep(Duration::from_millis(20));
    }
    let asked_to_stop = Instant::now();
    let interrupt = Command::new("kill")
        .args(["-INT", &running.id().to_string()])
        .status();
    assert!(interrupt.unwrap().success());
    let ended = running.wait_with_output().unwrap();
    assert!(asked_to_stop.elapsed() < Duration::from_secs(2));
    assert_eq!(ended.status.code(), Some(130));
    let said = String::from_utf8(ended.stderr).unwrap();
    assert!(said.ends_with("Stopped.\n"), "{said}");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
}

#[test]
fn the_report_has_the_numbers_of_the_track_and_notices_go_to_the_standard_error() {
    let (said, report) = reported(&folder("report"), &[&slad_gpx()]);
    assert_eq!(
        said,
        "Skipped 4 GPS jumps.\n\
         Downloading the terrain model: 2 tiles\n\
         Drawing the map\n"
    );
    assert_has(
        &report,
        &[
            r#""name": "Tre Cime di Lavaredo Piesze wędrówki""#,
            r#""distance_km": 7.5"#,
            r#""ascent_m": 878.0"#,
            r#""time_s": 8646.0"#,
            r#""stops": 1"#,
            r#""heart_rate": false"#,
            r#""map_credit": "Terrain: Mapterhorn. Map: © OpenStreetMap (ODbL)""#,
            r#""country": "Italy""#,
            r#""duration_s": 21.4"#,
            r#""matched": 0"#,
        ],
    );
}

#[test]
fn the_numbers_of_the_watch_and_the_choice_of_a_track_reach_the_report() {
    let folder = folder("watch");
    // The track twice, the second time with another name.
    changed(&folder, |text| {
        let (start, end) = (text.find("<trk>").unwrap(), text.find("</gpx>").unwrap());
        let again = text[start..end].replace("Tre Cime di Lavaredo", "Again");
        format!("{}{again}</gpx>", &text[..end])
    });
    let args = [
        "track.gpx",
        "--track",
        "2",
        "--distance",
        "7.25",
        "--ascent",
        "310",
    ];
    let (said, report) = reported(&folder, &args);
    assert!(said.contains("The film shows track number 2.\n"), "{said}");
    // 7.25 km is shown as 7.3: halves go up.
    assert_has(
        &report,
        &[
            r#""name": "Again Piesze wędrówki""#,
            r#""distance_km": 7.3"#,
            r#""ascent_m": 310.0"#,
        ],
    );
}

#[test]
fn the_options_of_the_texts_and_labels_reach_the_film() {
    let folder = folder("labels");
    fs::write(folder.join("own.txt"), "3.2 km Bench\n5 km Spring\n").unwrap();
    let gpx = slad_gpx();
    let film = |args: &[&str]| {
        let common = [gpx.as_str(), "--label-file", "own.txt"];
        reported(&folder, &[&common, args].concat()).1
    };
    let report = film(&["--name-language", "de,it"]);
    let places: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(places["places"][0]["name"], "Bench");
    assert_eq!(places["places"][0]["km"], 3.2);
    assert_eq!(places["places"][1]["name"], "Spring");
    assert_eq!(
        places["name_languages"],
        serde_json::json!(["de", "it", "en"])
    );
    let frame = || fs::read(folder.join("frame.png")).unwrap();
    // Each of them changes the picture.
    let plain = frame();
    for args in [
        &["--title", "Two\\nlines"][..],
        &["--subtitle", "A walk"],
        &["--language", "pl"],
        &["--color", "#3366CC"],
        &["--color-by", "slope"],
        &["--km-markers"],
        &["--counters"],
        &["--label-style", "badges"],
        &["--label-size", "1.5"],
        &["--minimap"],
        &["--timezone", "Asia/Tokyo"],
    ] {
        film(args);
        assert!(frame() != plain, "{args:?}");
    }
    let refused = gpxfilm(&[&gpx, "--color", "red"], &folder);
    assert_eq!(refused.status.code(), Some(2));
    let refused = gpxfilm(&[&gpx, "--rename", "Bench"], &folder);
    assert_eq!(refused.status.code(), Some(2));
}

#[test]
fn made_up_times_are_kept_with_keep_times() {
    let folder = folder("keep-times");
    changed(&folder, |text| text.replace("<time>2025", "<time>1970"));
    let (said, report) = reported(&folder, &["track.gpx"]);
    assert!(said.contains("start in 1970"), "{said}");
    assert_has(&report, &[r#""time_s": null"#]);
    let report = reported(&folder, &["track.gpx", "--keep-times"]).1;
    assert_has(&report, &[r#""time_s": 8646.0"#]);
}

#[test]
fn the_map_options_reach_the_map() {
    let folder = folder("map");
    let map = |args: &[&str]| {
        let gpx = slad_gpx();
        let common = [gpx.as_str(), "--no-osm", "--size", "320x180"];
        let ran = gpxfilm(
            &[&common, args, &["--map-only", "map.png"]].concat(),
            &folder,
        );
        let said = String::from_utf8(ran.stderr).unwrap();
        assert!(ran.status.success(), "{said}");
        (said, fs::read(folder.join("map.png")).unwrap())
    };
    let (_, natural) = map(&[]);
    assert!(natural.starts_with(PNG_SIGNATURE));
    assert_ne!(map(&["--map-style", "night"]).1, natural);
    let ran = gpxfilm(&[&slad_gpx(), "--map", "streets"], &folder);
    assert_eq!(ran.status.code(), Some(2));
    assert!(
        String::from_utf8(ran.stderr)
            .unwrap()
            .contains("choose terrain, topo, satellite, aerial")
    );
}

#[test]
fn check_maps_names_every_source_and_says_which_do_not_work() {
    // Without a network none does.
    let ran = gpxfilm(&["--check-maps"], Path::new("."));
    assert!(ran.status.success());
    let said = String::from_utf8(ran.stdout).unwrap();
    assert!(
        said.contains("PL  Orthophotomap: Główny Urząd Geodezji i Kartografii"),
        "{said}"
    );
    let failed = said
        .lines()
        .filter(|line| line.contains("FAIL  no answer"))
        .count();
    assert!(
        said.contains(&format!(
            "{failed} servers checked, {failed} did not respond."
        )),
        "{said}"
    );
}

#[test]
fn the_moments_of_the_intro_are_saved_without_ffmpeg() {
    let folder = folder("moments");
    let moments = |options: &[&str], name: &str| {
        let slad = slad_gpx();
        let mut args = vec![slad.as_str(), "--intro", "--moments", name, "--no-osm"];
        args.extend(["--size", "640x360", "--fps", "5", "--route-duration", "1"]);
        args.extend(options);
        let ran = command(&args, &folder).env("PATH", "").output().unwrap();
        let said = String::from_utf8_lossy(&ran.stderr).into_owned();
        assert!(ran.status.success(), "{said}");
        let json = fs::read_to_string(folder.join(name).join("moments.json")).unwrap();
        (
            serde_json::from_str::<serde_json::Value>(&json).unwrap(),
            said,
        )
    };
    // 2.4 s of the country, 6.5 s of flight and 1 s of dissolve.
    let (json, said) = moments(&[], "usual");
    let expected = serde_json::json!({ "intro_last": 43, "route_first": 49 });
    assert_eq!(json["moments"], expected);
    assert!(said.contains("Drawing the intro maps: 9"), "{said}");
    for name in ["intro_last", "route_first"] {
        let png = fs::read(folder.join(format!("usual/{name}.png"))).unwrap();
        assert!(png.starts_with(PNG_SIGNATURE));
    }
    let (json, _) = moments(&["--intro-duration", "2"], "short");
    assert_eq!(json["moments"]["intro_last"], 21);
}

#[test]
fn heic_photos_are_left_out_when_ffmpeg_cannot_read_them() {
    let photos = fixture("phone");
    let slad = slad_gpx();
    let mut args = vec![slad.as_str(), "--photos", photos.to_str().unwrap()];
    args.extend(["--no-osm", "--size", "320x180"]);
    args.extend(["--frame-only", "frame.png", "--report", "report.json"]);
    for stand_in in ["one-tile", "no-decoder"] {
        let folder = folder(stand_in);
        let programs = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/ffmpeg")
            .join(stand_in);
        let path = format!("{}:/usr/bin:/bin", programs.display());
        let ran = command(&args, &folder).env("PATH", path).output().unwrap();
        let said = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "{said}");
        let skipped = "The photo 1-phone.heic could not be read and is left out: its file is damaged or ffmpeg is too old.";
        assert!(said.contains(skipped), "{stand_in}: {said}");
        let report = fs::read_to_string(folder.join("report.json")).unwrap();
        let report: serde_json::Value = serde_json::from_str(&report).unwrap();
        let expected = serde_json::json!({ "matched": 1, "total": 2 });
        assert_eq!(report["photos"], expected);
    }
}
