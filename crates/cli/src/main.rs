// SPDX-License-Identifier: GPL-3.0-or-later

//! The command: a film of a GPX track, made from the terminal.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context, bail};
use clap::{Parser, Subcommand, ValueEnum};
use gpxfilm_engine::{
    Codec, ColorBy, Encoder, Encoding, Error, Event, FrameSize, Job, LabelStyle, Language, MapKind,
    MapStyle, Network, Progress, Scene, Settings, SourceCheck, Stage, Track, TrackOptions,
    check_aerial, check_sources, export, read_track,
};

// Progress is printed this many times in a film.
const PROGRESS_LINES: u32 = 20;
// The size and the frame rate of a draft.
const DRAFT_SIZE: FrameSize = FrameSize {
    width: 1280,
    height: 720,
};
const DRAFT_FPS: u32 = 30;
// The exit status of a command stopped with Ctrl+C.
const STOPPED: u8 = 130;

/// Make films from GPX tracks
#[derive(Parser)]
#[command(
    version,
    args_conflicts_with_subcommands = true,
    subcommand_negates_reqs = true
)]
struct Options {
    #[command(subcommand)]
    command: Option<Command>,
    /// The GPX file with the track
    #[arg(required_unless_present = "check_maps")]
    gpx: Option<PathBuf>,
    /// The film to write [default: the name of the GPX file with .mp4]
    #[arg(short, long, value_name = "FILE")]
    output: Option<PathBuf>,
    /// The size of the frame in pixels
    #[arg(long, value_name = "WIDTHxHEIGHT", default_value = "3840x2160", value_parser = frame_size)]
    size: FrameSize,
    /// Frames per second
    #[arg(long, default_value_t = 60)]
    fps: u32,
    /// How long the route takes to draw
    #[arg(long, value_name = "SECONDS", default_value_t = 16.0)]
    route_duration: f64,
    /// The quality of the film: 0 is lossless, 51 the worst
    #[arg(long, default_value_t = 16, value_parser = clap::value_parser!(u8).range(0..=51))]
    crf: u8,
    /// The format: h264 plays on every device, hevc makes a smaller file for
    /// newer phones, computers and TVs [default: h264]
    #[arg(long, value_name = "CODEC")]
    codec: Option<FilmCodec>,
    /// Encode on the graphics card (VAAPI)
    #[arg(long)]
    hardware: bool,
    /// The ffmpeg encoder to use, such as libsvtav1
    #[arg(long, value_name = "NAME")]
    encoder: Option<String>,
    /// Music for the background, played until the film ends
    #[arg(long, value_name = "FILE")]
    music: Option<PathBuf>,
    /// A quick draft: 1280x720 at 30 frames per second
    #[arg(long, conflicts_with_all = ["size", "fps"])]
    draft: bool,
    /// Start with an intro: a flight from the map of the whole country down to the route
    #[arg(long)]
    intro: bool,
    /// How long the flight of the intro takes
    #[arg(long, value_name = "SECONDS", default_value_t = 6.5)]
    intro_duration: f64,
    /// The most peaks the intro shows, over the region and over the route, 0 for none
    #[arg(long, value_name = "N", default_value_t = 5)]
    intro_peaks: usize,
    /// The most towns and villages the intro shows, 0 for none
    #[arg(long, value_name = "N", default_value_t = 4)]
    intro_places: usize,
    /// How far from the start the intro looks for peaks and places
    #[arg(long, value_name = "KM", default_value_t = 20.0)]
    intro_radius: f64,
    /// How long all the labels of the intro stay, from 0.5 to 20
    /// [default: about 1.3 over the region, 0.8 over the route]
    #[arg(long, value_name = "SECONDS")]
    intro_label_duration: Option<f64>,
    /// The same for the peaks over the route alone
    #[arg(long, value_name = "SECONDS")]
    intro_route_label_duration: Option<f64>,
    /// A folder with photos taken on the way; each appears where it was taken
    #[arg(long, value_name = "FOLDER")]
    photos: Option<PathBuf>,
    /// How long each photo is shown
    #[arg(long, value_name = "SECONDS", default_value_t = 2.5)]
    photo_duration: f64,
    /// The clock correction of the camera, above 0 if the camera clock was slow
    #[arg(
        long,
        value_name = "SECONDS",
        default_value_t = 0.0,
        allow_negative_numbers = true
    )]
    photo_offset: f64,
    /// The maximum number of photos, 0 for all
    #[arg(long, value_name = "N", default_value_t = 15)]
    photo_limit: usize,
    /// Pause at stops of at least this many minutes, 0 for no pauses
    #[arg(long, value_name = "MINUTES", default_value_t = 5.0)]
    stop_minutes: f64,
    /// End with an outro: a card with the numbers of the track
    #[arg(long)]
    outro: bool,
    /// How long the outro lasts
    #[arg(long, value_name = "SECONDS", default_value_t = 5.0)]
    outro_duration: f64,
    /// The number of the track or route to draw, when the file has several
    #[arg(long, value_name = "N")]
    track: Option<usize>,
    /// Keep suspicious times, even if they look made up by a route planner
    #[arg(long)]
    keep_times: bool,
    /// The distance from the watch, instead of the measured value
    #[arg(long, value_name = "KM")]
    distance: Option<f64>,
    /// The ascent from the watch, instead of the measured value
    #[arg(long, value_name = "M")]
    ascent: Option<f64>,
    /// The background: terrain, topo (hiking map, OpenTopoMap), satellite
    /// (satellite imagery, Sentinel-2), aerial (official aerial photos of
    /// the country of the route) or a custom map: an address of tiles with {z}, {x} and {y}, or of a WMS with {bbox}, {width} and {height}
    #[arg(long, value_name = "MAP", default_value = "terrain", value_parser = map_kind)]
    map: MapKind,
    /// The color style of the map; natural is that of the day, gray is black and white
    #[arg(long, value_name = "STYLE", default_value = "natural")]
    map_style: Style,
    /// Do not download OpenStreetMap data: the map has no roads, lakes or names
    #[arg(long)]
    no_osm: bool,
    /// The Overpass address to use instead of the public servers
    #[arg(long, value_name = "URL", global = true)]
    overpass: Option<String>,
    /// The Nominatim address to use instead of the public server
    #[arg(long, value_name = "URL", global = true)]
    nominatim: Option<String>,
    /// Sunlight from the sun's position halfway along the route
    #[arg(long)]
    sunlight: bool,
    /// The title, its lines separated with "\n" [default: the name of the track]
    #[arg(long, value_name = "TEXT")]
    title: Option<String>,
    /// The subtitle, under the title [default: the date of the track]
    #[arg(long, value_name = "TEXT")]
    subtitle: Option<String>,
    /// Without --title, take the name of the town and of the region from the map
    #[arg(long)]
    auto_title: bool,
    /// The language of the text in the film [default: that of the system]
    #[arg(long, value_name = "LANGUAGE")]
    language: Option<FilmLanguage>,
    /// The time zone of the times in the film, such as Europe/Rome [default: that of the system]
    #[arg(long, value_name = "ZONE")]
    timezone: Option<String>,
    /// A font for the title and the numbers
    #[arg(long, value_name = "TTF")]
    font: Option<PathBuf>,
    /// A logo in the top right corner of the film
    #[arg(long, value_name = "PNG")]
    logo: Option<PathBuf>,
    /// The color of the route
    #[arg(long, value_name = "#RRGGBB", default_value = "#E5202E", value_parser = colour)]
    color: [u8; 3],
    /// Color the route by data in the file
    #[arg(long, value_name = "DATA")]
    color_by: Option<Quantity>,
    /// Kilometer markers along the route
    #[arg(long)]
    km_markers: bool,
    /// Live counters: time, elevation, speed and heart rate
    #[arg(long)]
    counters: bool,
    /// Leave out the heart rate, even if the file has it
    #[arg(long)]
    no_heart_rate: bool,
    /// Leave the elevation out of the labels of the start and of the finish
    #[arg(long)]
    no_end_elevation: bool,
    /// Do not name the start and the finish after the nearest hut or place
    #[arg(long)]
    no_end_names: bool,
    /// The most places on the route to label
    #[arg(long, value_name = "N", default_value_t = 6)]
    places: usize,
    /// The most peaks to label off the route
    #[arg(long, value_name = "N", default_value_t = 3)]
    peaks: usize,
    /// The label style: strong is outlined, badges is on badges
    #[arg(long, value_name = "STYLE", default_value = "strong")]
    label_style: Labels,
    /// How large the labels of the map are, from 0.7 to 2
    #[arg(long, value_name = "X", default_value_t = 1.0)]
    label_size: f64,
    /// Name languages for the places on the map, such as it or de,it
    #[arg(long, value_name = "CODES", value_delimiter = ',')]
    name_language: Vec<String>,
    /// Rename a place (can be given more than once)
    #[arg(long, value_name = "OLD=NEW", value_parser = renaming)]
    rename: Vec<(String, String)>,
    /// Leave out places whose name has this text in it (can be given more than once)
    #[arg(long, value_name = "NAME")]
    skip: Vec<String>,
    /// Custom labels, one per line: "46.6187, 12.3085 Name", "3.2 km Name" or "12:39 Name"
    #[arg(long, value_name = "FILE")]
    label_file: Option<PathBuf>,
    /// Background names: lakes and towns in smaller type
    #[arg(long)]
    background_names: bool,
    /// The country outline in a corner of the film
    #[arg(long)]
    minimap: bool,
    /// Check which servers of aerial photos (--map aerial) respond now, and exit
    #[arg(long)]
    check_maps: bool,
    /// Write a description of the film as a JSON file: its numbers, places and peaks
    #[arg(long, value_name = "JSON")]
    report: Option<PathBuf>,
    /// Write the frame with the whole route as a PNG file and make no film
    #[arg(long, value_name = "PNG")]
    frame_only: Option<PathBuf>,
    /// Also write the frame with the whole route as a PNG file
    #[arg(long, value_name = "PNG")]
    frame: Option<PathBuf>,
    /// Also write pictures for slides: the map, each place and the whole route
    #[arg(long, value_name = "FOLDER")]
    slides: Option<PathBuf>,
    /// Write the frames of the named moments of the film as PNG files, with
    /// their numbers in moments.json, and make no film
    #[arg(long, value_name = "FOLDER")]
    moments: Option<PathBuf>,
    /// Write the map without the route as a PNG file and make no film
    #[arg(long, value_name = "PNG")]
    map_only: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Check data sources: send one small request to every map and data server
    CheckSources,
}

#[derive(Clone, Copy, ValueEnum)]
enum Style {
    Natural,
    Night,
    Light,
    Gray,
}

impl From<Style> for MapStyle {
    fn from(style: Style) -> Self {
        match style {
            Style::Natural => Self::Natural,
            Style::Night => Self::Night,
            Style::Light => Self::Light,
            Style::Gray => Self::Gray,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum FilmCodec {
    H264,
    Hevc,
}

impl From<FilmCodec> for Codec {
    fn from(codec: FilmCodec) -> Self {
        match codec {
            FilmCodec::H264 => Self::H264,
            FilmCodec::Hevc => Self::Hevc,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum FilmLanguage {
    En,
    Pl,
}

impl From<FilmLanguage> for Language {
    fn from(language: FilmLanguage) -> Self {
        match language {
            FilmLanguage::En => Self::English,
            FilmLanguage::Pl => Self::Polish,
        }
    }
}

impl FilmLanguage {
    // The language of the system, where gettext looks for it.
    fn of_system() -> Self {
        let set = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|name| env::var(name).ok().filter(|value| !value.is_empty()));
        // LANGUAGE is a list, the first one the program knows counts.
        set.iter()
            .flat_map(|value| value.split(':'))
            .find_map(|language| match language.get(..2)? {
                "en" => Some(Self::En),
                "pl" => Some(Self::Pl),
                _ => None,
            })
            .unwrap_or(Self::En)
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Quantity {
    Slope,
    Speed,
    HeartRate,
    Elevation,
}

impl From<Quantity> for ColorBy {
    fn from(quantity: Quantity) -> Self {
        match quantity {
            Quantity::Slope => Self::Slope,
            Quantity::Speed => Self::Speed,
            Quantity::HeartRate => Self::HeartRate,
            Quantity::Elevation => Self::Elevation,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Labels {
    Plain,
    Strong,
    Badges,
}

impl From<Labels> for LabelStyle {
    fn from(labels: Labels) -> Self {
        match labels {
            Labels::Plain => Self::Plain,
            Labels::Strong => Self::Strong,
            Labels::Badges => Self::Badges,
        }
    }
}

fn colour(text: &str) -> Result<[u8; 3], String> {
    let digits = text.trim_start_matches('#');
    let is_colour = digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    let value = u32::from_str_radix(digits, 16).ok().filter(|_| is_colour);
    let [_, red, green, blue] = value
        .ok_or("a color is written as #RRGGBB, for example #E5202E")?
        .to_be_bytes();
    Ok([red, green, blue])
}

fn renaming(text: &str) -> Result<(String, String), String> {
    let (old, new) = text
        .split_once('=')
        .ok_or("a change of a name is written as OLD=NEW")?;
    Ok((old.into(), new.into()))
}

fn map_kind(text: &str) -> Result<MapKind, String> {
    match text {
        "terrain" => Ok(MapKind::Terrain),
        "topo" => Ok(MapKind::Topo),
        "satellite" => Ok(MapKind::Satellite),
        "aerial" => Ok(MapKind::Aerial),
        address if address.contains("://") => Ok(MapKind::Tiles(address.into())),
        _ => Err("choose terrain, topo, satellite, aerial or an address of tiles".into()),
    }
}

fn frame_size(text: &str) -> Result<FrameSize, String> {
    let sides = text
        .split_once('x')
        .and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)));
    let (width, height) =
        sides.ok_or("the size is written as WIDTHxHEIGHT, for example 1920x1080")?;
    Ok(FrameSize { width, height })
}

fn main() -> anyhow::Result<ExitCode> {
    let options = Options::parse();
    if let Some(Command::CheckSources) = options.command {
        print_source_checks(&options)?;
    } else if options.check_maps {
        print_aerial_checks(&options)?;
    } else if let Err(error) = make(options) {
        if let Some(Error::Cancelled) = error.downcast_ref() {
            writeln!(io::stderr(), "Stopped.")?;
            return Ok(ExitCode::from(STOPPED));
        }
        return Err(error);
    }
    Ok(ExitCode::SUCCESS)
}

// Makes what the options ask for: the film, or a picture of it.
fn make(options: Options) -> anyhow::Result<()> {
    let gpx = options.gpx.clone().context("No GPX file was named.")?;
    let network = network(cache_folder()?, &options);
    let console = Mutex::new(Console::default());
    // A panic in a print leaves nothing half done: the next line is printed.
    let job = Arc::new(Job::new(move |event| {
        console
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .print(&event);
    }));
    let stopped = Arc::clone(&job);
    ctrlc::set_handler(move || stopped.cancel())
        .context("Ctrl+C could not be set up to stop the film.")?;

    // Before any work, so that a missing encoder is told at once.
    let only_pictures =
        options.frame_only.is_some() || options.map_only.is_some() || options.moments.is_some();
    let encoder = if only_pictures {
        None
    } else {
        let encoding = Encoding {
            codec: options.codec.map(Into::into),
            crf: options.crf,
            hardware: options.hardware,
            encoder: options.encoder.clone(),
        };
        Some(Encoder::find(&encoding, Path::new("ffmpeg"), &job)?)
    };
    let music = options.music.clone();
    if let Some(music) = &music {
        fs::File::open(music).with_context(|| not_read(music))?;
    }
    let track_options = TrackOptions {
        keep_times: options.keep_times,
        track: options.track,
        distance_km: options.distance,
        ascent_m: options.ascent,
        no_heart_rate: options.no_heart_rate,
    };
    let track = read_track(&gpx, &track_options, Some(&network), &job)
        .with_context(|| format!("The film could not be prepared from {}.", gpx.display()))?;
    let (report_file, slides) = (options.report.clone(), options.slides.clone());
    let pictures = [options.frame.clone(), options.frame_only.clone()];
    let (map_only, moments) = (options.map_only.clone(), options.moments.clone());
    let output = options
        .output
        .clone()
        .unwrap_or_else(|| gpx.with_extension("mp4"));
    let scene = Scene::new(&track, &settings(options), &network, &job)
        .context("The film could not be prepared.")?;
    if let Some(json) = report_file {
        fs::write(&json, format!("{:#}\n", report(&track, &scene)))
            .with_context(|| not_written(&json))?;
    }
    if let Some(folder) = slides {
        scene.save_slides(&folder)?;
    }
    if let Some(folder) = moments {
        save_moments(&scene, &folder)?;
    }
    if let Some(png) = map_only {
        scene.map().save_png(&png)?;
    }
    for png in pictures.iter().flatten() {
        scene.last_frame().save_png(png)?;
    }
    if let Some(encoder) = encoder {
        export(&scene, &encoder, music.as_deref(), &output, &job)
            .with_context(|| format!("The film could not be exported to {}.", output.display()))?;
        writeln!(io::stdout(), "{}", output.display())?;
    }
    Ok(())
}

fn not_read(path: &Path) -> String {
    format!("The file {} could not be read.", path.display())
}

fn not_written(path: &Path) -> String {
    format!("The file {} could not be written.", path.display())
}

fn save_moments(scene: &Scene, folder: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(folder).with_context(|| not_written(folder))?;
    let mut numbers = serde_json::Map::new();
    for (name, frame) in scene.moments() {
        let png = folder.join(format!("{name}.png"));
        scene.frame(frame).save_png(&png)?;
        numbers.insert(name.into(), frame.into());
    }
    let json = serde_json::json!({ "frames": scene.frame_count(), "moments": numbers });
    let file = folder.join("moments.json");
    fs::write(&file, format!("{json:#}\n")).with_context(|| not_written(&file))
}

// What the options say of the look of the film.
fn settings(options: Options) -> Settings {
    let (size, fps) = if options.draft {
        (DRAFT_SIZE, DRAFT_FPS)
    } else {
        (options.size, options.fps)
    };
    Settings {
        size,
        fps,
        route_duration_s: options.route_duration,
        intro: options.intro,
        intro_duration_s: options.intro_duration,
        intro_peaks: options.intro_peaks,
        intro_places: options.intro_places,
        intro_radius_km: options.intro_radius,
        intro_region_label_s: options.intro_label_duration,
        intro_route_label_s: options
            .intro_route_label_duration
            .or(options.intro_label_duration),
        stop_minutes: options.stop_minutes,
        photos: options.photos,
        photo_duration_s: options.photo_duration,
        photo_offset_s: options.photo_offset,
        photo_limit: options.photo_limit,
        outro: options.outro,
        outro_duration_s: options.outro_duration,
        map: options.map,
        map_style: options.map_style.into(),
        map_features: !options.no_osm,
        sunlight: options.sunlight,
        title: options.title.map(|title| title.replace("\\n", "\n")),
        subtitle: options.subtitle,
        auto_title: options.auto_title,
        language: options
            .language
            .unwrap_or_else(FilmLanguage::of_system)
            .into(),
        time_zone: options.timezone,
        font: options.font,
        logo: options.logo,
        color: options.color,
        color_by: options.color_by.map(Into::into),
        km_markers: options.km_markers,
        counters: options.counters,
        end_elevation: !options.no_end_elevation,
        end_names: !options.no_end_names,
        places: options.places,
        peaks: options.peaks,
        label_style: options.label_style.into(),
        label_size: options.label_size,
        name_languages: options.name_language,
        renamed: options.rename,
        skipped: options.skip,
        label_file: options.label_file,
        background_names: options.background_names,
        minimap: options.minimap,
    }
}

// The film as its frames show it: distances to a tenth of a kilometre, the
// ascent and the times whole.
fn report(track: &Track, scene: &Scene) -> serde_json::Value {
    let km = |metres: f64| (metres / 100.0).round() / 10.0;
    let places: Vec<_> = scene
        .places()
        .iter()
        .map(|place| serde_json::json!({ "name": place.name, "km": km(place.distance_m) }))
        .collect();
    serde_json::json!({
        "name": track.name(),
        "distance_km": km(track.distance_m()),
        "ascent_m": scene.ascent_m().round(),
        "time_s": track.time_s().map(f64::round),
        "stops": scene.stop_count(),
        "photos": { "matched": scene.photo_count(), "total": scene.photo_files() },
        "heart_rate": track.has_heart_rate(),
        "places": places,
        "peaks": scene.peaks(),
        "country": scene.country(),
        "name_languages": scene.name_languages(),
        "map_credit": scene.map_credit(),
        "duration_s": (scene.duration_s() * 10.0).round() / 10.0,
    })
}

// Where the downloads are kept: the folder GPXFILM_CACHE_DIR, or the one
// for caches of the user.
fn cache_folder() -> anyhow::Result<PathBuf> {
    let named = |name| {
        env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if let Some(folder) = named("GPXFILM_CACHE_DIR") {
        return Ok(folder);
    }
    let caches = if cfg!(target_os = "macos") {
        named("HOME").map(|home| home.join("Library/Caches"))
    } else {
        named("XDG_CACHE_HOME").or_else(|| named("HOME").map(|home| home.join(".cache")))
    };
    let caches =
        caches.context("There is no folder for downloads. Set HOME or GPXFILM_CACHE_DIR.")?;
    Ok(caches.join("gpxfilm"))
}

// The events of a film as lines on the standard error.
#[derive(Default)]
struct Console {
    stage: Option<Stage>,
    // The share of the film printed last, in PROGRESS_LINES.
    lines: u32,
}

impl Console {
    fn print(&mut self, event: &Event) {
        let line = match event {
            Event::Notice(notice) => Some(notice.to_string()),
            Event::Progress(progress) => self.progress(*progress),
        };
        if let Some(line) = line {
            // What cannot be shown is no reason to stop the film.
            let _ = writeln!(io::stderr(), "{line}");
        }
    }

    // A line when a stage starts, and one each time another twentieth of
    // the film is done.
    fn progress(&mut self, Progress { stage, done, total }: Progress) -> Option<String> {
        if self.stage == Some(Stage::Intro) && stage == Stage::Terrain {
            // The terrain of each of its maps.
            return None;
        }
        if self.stage != Some(stage) {
            self.stage = Some(stage);
            return match stage {
                Stage::Terrain => Some(format!("Downloading the terrain model: {total} tiles")),
                Stage::MapFeatures => Some("Downloading OpenStreetMap data".into()),
                Stage::MapTiles => Some(format!("Downloading the map: {total} tiles")),
                Stage::Background => Some("Drawing the map".into()),
                Stage::Intro => Some(format!("Drawing the intro maps: {total}")),
                Stage::Frames | Stage::Saving => None,
            };
        }
        let lines = done * PROGRESS_LINES / total.max(1);
        if stage != Stage::Frames || lines == self.lines {
            return None;
        }
        self.lines = lines;
        Some(format!("{:3}%", lines * 100 / PROGRESS_LINES))
    }
}

fn network(cache: PathBuf, options: &Options) -> Network {
    let mut network = Network::new(cache);
    if let Some(server) = &options.overpass {
        network.overpass = vec![server.clone()];
    }
    if let Some(server) = &options.nominatim {
        network.nominatim.clone_from(server);
    }
    network
}

// An empty folder for the answers of a check, removed after it.
fn with_empty_cache<T>(options: &Options, check: impl FnOnce(&Network) -> T) -> anyhow::Result<T> {
    let folder = env::temp_dir().join(format!("gpxfilm-check-{}", std::process::id()));
    fs::create_dir_all(&folder).with_context(|| not_written(&folder))?;
    let checked = check(&network(folder.clone(), options));
    fs::remove_dir_all(&folder)
        .with_context(|| format!("The folder {} could not be removed.", folder.display()))?;
    Ok(checked)
}

fn print_source_checks(options: &Options) -> anyhow::Result<()> {
    let (mut asked, mut failed) = (0, 0);
    with_empty_cache(options, |network| {
        check_sources(network, |check| {
            asked += 1;
            failed += u32::from(check.result.is_err());
            // The last line tells the result, whatever became of this one.
            let _ = print_check(check);
            ControlFlow::Continue(())
        });
    })?;
    writeln!(
        io::stdout(),
        "\n{asked} servers checked, {failed} did not respond"
    )?;
    if failed > 0 {
        bail!("{failed} of {asked} servers did not respond.");
    }
    Ok(())
}

fn print_aerial_checks(options: &Options) -> anyhow::Result<()> {
    let checks = with_empty_cache(options, check_aerial)?;
    for check in &checks {
        print_check(check)?;
    }
    let failed = checks.iter().filter(|check| check.result.is_err()).count();
    writeln!(
        io::stdout(),
        "\n{} servers checked, {} did not respond. Where a server does not respond, the map \
         comes from another source or the film shows satellite imagery.",
        checks.len(),
        failed
    )?;
    Ok(())
}

fn print_check(check: &SourceCheck) -> io::Result<()> {
    let SourceCheck {
        name,
        took_s,
        result,
    } = check;
    let (verdict, answer) = match result {
        Ok(answer) => ("OK", answer),
        Err(why) => ("FAIL", why),
    };
    writeln!(
        io::stdout(),
        "{name:56} {took_s:5.1} s  {verdict:4}  {answer}"
    )
}
