// SPDX-License-Identifier: GPL-3.0-or-later

//! What the tour does, in its order.

use std::env;
use std::path::{Path, PathBuf};

use adw::prelude::*;
use gpxfilm_engine::{ColorBy, LabelStyle, Language, MapKind, MapStyle, Settings, TrackOptions};
use gtk::gdk;

use super::{About, Tour};
use crate::choose;
use crate::config::cache_folder;
use crate::export_dialog::ExportDialog;
use crate::film_page::FilmPage;
use crate::new_film;
use crate::sentences::number;

pub(super) async fn walk(tour: &Tour) {
    start(tour).await;
    if tour.takes_pictures() {
        pictures(tour).await;
        tour.done("pictures");
    }
    errors(tour).await;
    tour.done("start");
    preview(tour).await;
    tour.done("preview");
    main_options(tour).await;
    track_options(tour).await;
    tour.done("main options and the route");
    intro_options(tour).await;
    tour.done("intro");
    label_options(tour).await;
    tour.done("labels");
    way_options(tour).await;
    photo_options(tour).await;
    tour.done("the way, photos and timing");
    preferences(tour).await;
    tour.done("preferences");
    export(tour).await;
    tour.done("export");
}

fn fixture(name: &str) -> PathBuf {
    let gpx = env::var("GPXFILM_DEBUG_GPX").unwrap_or_default();
    Path::new(&gpx).with_file_name(name)
}

async fn start(tour: &Tour) {
    tour.settle().await;
    tour.click("start_menu_button").await;
    tour.click("start_menu_button").await;
    choose::answer_next(fixture("SLAD.gpx"));
    tour.click("start_open_button").await;
    film_is_ready(tour).await;
}

// When something of the intro is, in seconds of the film.
fn moment_s(page: &FilmPage, wanted: &str) -> Option<f64> {
    let moments = page.scene()?.moments();
    let (_, frame) = moments.iter().find(|(name, _)| *name == wanted)?;
    Some(f64::from(*frame) / 60.0)
}

// The screens as a new film has them, before the tour changes anything.
async fn pictures(tour: &Tour) {
    tour.window.open(fixture("SLAD.gpx"));
    film_is_ready(tour).await;
    tour.picture("film", About::Window).await;
    for (link, name) in [
        ("track_link", "track"),
        ("intro_link", "intro"),
        ("labels_link", "labels"),
        ("way_link", "way"),
        ("photos_more_link", "photos"),
        ("timing_link", "timing"),
    ] {
        if name == "intro" {
            tour.click("intro_row").await;
            film_is_ready(tour).await;
        }
        open_page(tour, link).await;
        if name == "intro" {
            let page = tour.window.film_page();
            page.seek(moment_s(&page, "region_all_in").unwrap_or_default());
            film_is_ready(tour).await;
        }
        tour.picture(name, About::Options).await;
        leave_page(tour).await;
        if name == "intro" {
            tour.click("intro_row").await;
            film_is_ready(tour).await;
            tour.window.film_page().seek(f64::MAX);
        }
    }
    for (action, name) in [
        ("app.about", "about"),
        ("app.shortcuts", "shortcuts"),
        ("win.preferences", "preferences"),
        ("win.export", "export"),
    ] {
        // What is in the first two is of libadwaita.
        let seen = tour.seen.borrow().clone();
        open_from_menu(tour, action);
        tour.settle().await;
        tour.picture(name, About::Window).await;
        let dialog = tour.window.visible_dialog();
        if let Some(dialog) = dialog.and_downcast::<adw::PreferencesDialog>() {
            dialog.set_visible_page_name("data");
            tour.settle().await;
            tour.picture("preferences-data", About::Window).await;
        }
        tour.close_dialog();
        tour.settle().await;
        tour.seen.replace(seen);
    }
    start_export(tour, "pictures").await;
    tour.picture("exporting", About::Window).await;
    let page = tour.window.export_page();
    tour.expect("the film is made", || !page.is_working()).await;
    tour.picture("exported", About::Window).await;
    tour.click("back_button").await;
}

// Files that are no film, and what is said about them.
async fn errors(tour: &Tour) {
    for name in ["gpx/broken.gpx.gz", "gpx/one_point.gpx"] {
        tour.window.open(fixture(name));
        let is_told = || tour.find("error_details").is_some();
        tour.expect("an error is told", is_told).await;
        if name.starts_with("gpx/broken") {
            tour.picture("error", About::Window).await;
        }
        tour.click("error_details").await;
        tour.click("copy_details").await;
        tour.close_dialog();
        tour.settle().await;
        if tour.find("start_open_button").is_none() {
            tour.problem("the start page did not come back");
        }
    }
    // The file opened before is offered there.
    tour.picture("recent", About::Window).await;
    tour.click("recent_row").await;
    film_is_ready(tour).await;
}

// In how many lines each of the labels that `is_wanted` picks stands; None
// for one cut short.
fn lines_of(widget: &gtk::Widget, is_wanted: &dyn Fn(&gtk::Label) -> bool) -> Vec<Option<i32>> {
    let mut lines = Vec::new();
    if let Some(label) = widget.downcast_ref::<gtk::Label>()
        && label.is_mapped()
        && is_wanted(label)
    {
        let layout = label.layout();
        lines.push((!layout.is_ellipsized()).then(|| layout.line_count()));
    }
    let mut child = widget.first_child();
    while let Some(inside) = child {
        lines.extend(lines_of(&inside, is_wanted));
        child = inside.next_sibling();
    }
    lines
}

// Whether the frame of the preview has pixels of a color.
fn frame_has(tour: &Tour, color: [u8; 3]) -> bool {
    let Some(frame) = tour.window.film_page().shown_frame() else {
        return false;
    };
    let stride = frame.width() as usize * 4;
    let mut pixels = vec![0; stride * frame.height() as usize];
    frame.download(&mut pixels, stride);
    // Cairo keeps a pixel as blue, green, red and alpha here.
    let [red, green, blue] = color;
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel[..3] == [blue, green, red])
}

async fn film_is_ready(tour: &Tour) {
    let page = tour.window.film_page();
    let ready = || !page.is_busy() && page.scene().is_some();
    tour.expect("the film is ready", ready).await;
}

// Waits for the film with the options changed, and checks them.
async fn film_has(tour: &Tour, what: &str, has: impl Fn(&Settings, &TrackOptions) -> bool) {
    film_is_ready(tour).await;
    let film = tour.window.film_page().film();
    if !film.is_some_and(|film| has(&film.settings, &film.options)) {
        tour.problem(&format!("the film does not have {what}"));
    }
}

// Waits for the preview in the size of its place in the window.
async fn shows_width(tour: &Tour, width: i32) {
    let page = tour.window.film_page();
    let is_shown = || {
        page.shown_frame()
            .is_some_and(|frame| frame.width() == width)
    };
    tour.expect(&format!("the preview has {width} pixels"), is_shown)
        .await;
}

async fn preview(tour: &Tour) {
    let page = tour.window.film_page();
    tour.click("menu_button").await;
    tour.click("menu_button").await;
    tour.click("options_button").await;
    if tour.find("title_row").is_some() {
        tour.problem("the options did not go away");
    }
    tour.click("options_button").await;
    // The preview is as wide as its part of the window of 1200 pixels.
    if page.picture_width() < 800 {
        tour.problem(&format!("the preview is {} wide", page.picture_width()));
    }
    shows_width(tour, 960).await;
    // In a narrow window the options are a sheet, opened from the menu.
    tour.window.set_default_size(360, 720);
    let is_narrow = || tour.window.width() < 600 && tour.find("export_button").is_some();
    tour.expect("the window is narrow", is_narrow).await;
    tour.settle().await;
    if tour.find("open_button").is_some() || tour.find("options_button").is_some() {
        tour.problem("the narrow window has the buttons of the wide one");
    }
    let title = "Tre Cime di Lavaredo";
    if lines_of(tour.window.upcast_ref(), &|label| label.label() == title) != [Some(1)] {
        tour.problem("the narrow window has no room for the title");
    }
    shows_width(tour, 640).await;
    open_from_menu(tour, "win.toggle-options");
    let is_open = || tour.find("title_row").is_some();
    tour.expect("the options come from below", is_open).await;
    tour.click("sheet.close").await;
    let is_closed = || tour.find("title_row").is_none();
    tour.expect("the options go away", is_closed).await;
    tour.window.set_default_size(1200, 900);
    let is_wide = || tour.window.width() > 1000 && tour.find("time_scale").is_some();
    tour.expect("the window is wide", is_wide).await;
    tour.settle().await;
    tour.change("time_scale", |scale: &gtk::Scale| {
        scale.emit_by_name::<bool>("change-value", &[&gtk::ScrollType::Jump, &3.0_f64]);
    });
    tour.expect("the slider moved", || (page.time_s() - 3.0).abs() < 0.01)
        .await;
    tour.click("play_button").await;
    tour.expect("the film plays", || page.time_s() > 3.3).await;
    tour.click("play_button").await;
    let stopped_s = page.time_s();
    tour.settle().await;
    if page.time_s() > stopped_s {
        tour.problem("the film did not stop");
    }
    // Another file from here.
    choose::answer_next(fixture("tatry.gpx"));
    tour.click("open_button").await;
    film_is_ready(tour).await;
    tour.window.open(fixture("SLAD.gpx"));
    film_is_ready(tour).await;
}

async fn main_options(tour: &Tour) {
    tour.write("title_row", "Three Peaks").await;
    tour.write("subtitle_row", "In July").await;
    tour.choose("map_style_row", 1).await;
    tour.change("color_button", |button: &gtk::ColorDialogButton| {
        button.set_rgba(&gdk::RGBA::BLUE);
    });
    tour.used("color_row");
    tour.click("outro_row").await;
    film_has(tour, "its main options", |settings, _| {
        settings.title.as_deref() == Some("Three Peaks")
            && settings.subtitle.as_deref() == Some("In July")
            && settings.map_style == MapStyle::Night
            && settings.color == [0, 0, 255]
            && settings.outro
    })
    .await;
    if !frame_has(tour, [0, 0, 255]) {
        tour.problem("the preview does not have the color of the route");
    }
    tour.write("title_row", "").await;
    tour.choose("map_style_row", 0).await;
    // The tiles of this map do not come here; the next change ends the
    // waiting for them.
    tour.choose("map_row", 1).await;
    let page = tour.window.film_page();
    let has_map = || {
        page.film()
            .is_some_and(|film| film.settings.map == MapKind::Topo)
    };
    tour.expect("the hiking map is asked for", has_map).await;
    tour.choose("map_row", 0).await;
    film_has(tour, "the title of its track", |settings, _| {
        settings.title.is_none()
    })
    .await;
}

async fn open_page(tour: &Tour, link: &str) {
    tour.click("more_link").await;
    tour.click(link).await;
}

async fn leave_page(tour: &Tour) {
    tour.click("navigation.pop").await;
    tour.click("navigation.pop").await;
}

async fn track_options(tour: &Tour) {
    open_page(tour, "track_link").await;
    tour.click("keep_times_row").await;
    tour.set_number("distance_row", 8.2).await;
    tour.set_number("ascent_row", 900.0).await;
    tour.write("time_zone_row", "Asia/Tokyo").await;
    film_has(tour, "the numbers of the watch", |settings, options| {
        options.keep_times
            && options.distance_km == Some(8.2)
            && options.ascent_m == Some(900.0)
            && settings.time_zone.as_deref() == Some("Asia/Tokyo")
    })
    .await;
    tour.set_number("distance_row", 0.0).await;
    film_has(tour, "the measured distance", |_, options| {
        options.distance_km.is_none()
    })
    .await;
    leave_page(tour).await;
}

async fn intro_options(tour: &Tour) {
    let page = tour.window.film_page();
    tour.click("intro_row").await;
    film_is_ready(tour).await;
    open_page(tour, "intro_link").await;
    let rows = tour.find("flight_row");
    let group = rows.and_then(|row| row.ancestor(adw::PreferencesPage::static_type()));
    if let Some(page) = group {
        let lines = lines_of(&page, &|_| true);
        if lines.iter().any(|lines| *lines != Some(1)) {
            tour.problem("an option of the intro does not stand in one line");
        }
    }
    // A number is read and written with the separator of the language.
    tour.change("flight_row", |row: &adw::SpinRow| {
        row.set_text("7,5");
        row.update();
        if (row.value() - 7.5).abs() > 0.01 || row.text() != number(7.5, 1) {
            tour.problem(&format!("7,5 became {}", row.text()));
        }
    });
    tour.set_number("intro_peaks_row", 3.0).await;
    tour.set_number("intro_places_row", 2.0).await;
    // The tests have the terrain for this radius alone.
    tour.set_number("radius_row", 15.0).await;
    tour.set_number("radius_row", 20.0).await;
    tour.set_number("flight_row", 5.0).await;
    tour.set_number("region_label_row", 3.0).await;
    tour.set_number("route_label_row", 2.0).await;
    film_has(tour, "the options of the intro", |settings, _| {
        settings.intro
            && settings.intro_peaks == 3
            && settings.intro_places == 2
            && (settings.intro_radius_km - 20.0).abs() < 0.01
            && (settings.intro_duration_s - 5.0).abs() < 0.01
            && settings.intro_region_label_s == Some(3.0)
            && settings.intro_route_label_s == Some(2.0)
    })
    .await;
    tour.click("end_elevation_row").await;
    tour.click("end_names_row").await;
    film_has(tour, "the labels of its ends", |settings, _| {
        !settings.end_elevation && !settings.end_names
    })
    .await;
    // The preview went to the first frame of the route.
    let route = moment_s(&page, "route_first");
    if !route.is_some_and(|route_s| (page.time_s() - route_s).abs() < 0.05) {
        tour.problem(&format!(
            "the preview is at {} s, the changed option at {route:?} s",
            page.time_s()
        ));
    }
    leave_page(tour).await;
    tour.click("intro_row").await;
    film_is_ready(tour).await;
}

async fn label_options(tour: &Tour) {
    open_page(tour, "labels_link").await;
    tour.set_number("places_row", 4.0).await;
    tour.set_number("peaks_row", 2.0).await;
    tour.click("background_names_row").await;
    tour.choose("label_style_row", 2).await;
    tour.set_number("label_size_row", 1.3).await;
    tour.write("name_languages_row", "it, de").await;
    let own = tour.file("labels.txt", "3.2 km Bench\n");
    choose::answer_next(own.clone());
    tour.click("label_file_button").await;
    film_has(tour, "the options of the labels", |settings, _| {
        settings.places == 4
            && settings.peaks == 2
            && settings.background_names
            && settings.label_style == LabelStyle::Badges
            && (settings.label_size - 1.3).abs() < 0.001
            && settings.name_languages == ["it", "de"]
            && settings.label_file.as_ref() == Some(&own)
    })
    .await;
    // The first label takes another name, goes away and comes back.
    let page = tour.window.film_page();
    let has = |name: &str| {
        let scene = page.scene();
        !page.is_busy() && scene.is_some_and(|scene| scene.places().iter().any(|p| p.name == name))
    };
    tour.expect("the own label is there", || has("Bench")).await;
    tour.click("name_button").await;
    let is_open = || tour.find("name_entry").is_some();
    tour.expect("what can be done with a label is shown", is_open)
        .await;
    tour.change("name_entry", |entry: &gtk::Entry| {
        entry.set_text("New Name")
    });
    tour.click("name_rename").await;
    tour.expect("the label has its new name", || has("New Name"))
        .await;
    tour.click("name_button").await;
    let is_open = || tour.find("name_skip").is_some();
    tour.expect("the label can be left out", is_open).await;
    tour.click("name_skip").await;
    tour.expect("the label is gone", || !has("New Name") && !page.is_busy())
        .await;
    tour.click("label_file_clear").await;
    film_is_ready(tour).await;
}

async fn way_options(tour: &Tour) {
    leave_page(tour).await;
    open_page(tour, "way_link").await;
    tour.choose("color_by_row", 1).await;
    tour.click("km_markers_row").await;
    tour.set_number("stops_row", 0.0).await;
    tour.click("counters_row").await;
    tour.click("heart_rate_row").await;
    tour.click("minimap_row").await;
    tour.click("sunlight_row").await;
    film_has(tour, "the options of the way", |settings, options| {
        settings.color_by == Some(ColorBy::Slope)
            && settings.km_markers
            && settings.stop_minutes <= 0.0
            && settings.counters
            && options.no_heart_rate
            && settings.minimap
            && settings.sunlight
    })
    .await;
    leave_page(tour).await;
}

async fn photo_options(tour: &Tour) {
    open_page(tour, "photos_more_link").await;
    choose::answer_next(fixture("photos"));
    tour.click("photos_button").await;
    tour.set_number("photo_duration_row", 1.0).await;
    tour.set_number("photo_limit_row", 2.0).await;
    tour.set_number("photo_offset_row", 1.0).await;
    film_has(tour, "the photos", |settings, _| {
        settings.photos.is_some()
            && (settings.photo_duration_s - 1.0).abs() < 0.01
            && settings.photo_limit == 2
            && (settings.photo_offset_s - 1.0).abs() < 0.01
    })
    .await;
    if tour
        .window
        .film_page()
        .scene()
        .map(|scene| scene.photo_count())
        != Some(2)
    {
        tour.problem("the film does not have two photos");
    }
    tour.click("copy_button").await;
    tour.click("photos_clear").await;
    leave_page(tour).await;
    tour.click("photos_link").await;
    tour.click("navigation.pop").await;
    open_page(tour, "timing_link").await;
    tour.set_number("route_duration_row", 5.0).await;
    tour.set_number("outro_duration_row", 2.0).await;
    film_has(tour, "its timing", |settings, _| {
        settings.photos.is_none()
            && (settings.route_duration_s - 5.0).abs() < 0.01
            && (settings.outro_duration_s - 2.0).abs() < 0.01
    })
    .await;
    leave_page(tour).await;
}

fn open_from_menu(tour: &Tour, action: &str) {
    if WidgetExt::activate_action(&tour.window, action, None).is_err() {
        tour.problem(&format!("the menu has no {action}"));
    }
}

async fn preferences(tour: &Tour) {
    for action in ["app.about", "app.shortcuts"] {
        open_from_menu(tour, action);
        let is_open = || tour.window.visible_dialog().is_some();
        // What is in these dialogs is of libadwaita.
        let seen = tour.seen.borrow().clone();
        tour.expect("the dialog opens", is_open).await;
        tour.close_dialog();
        tour.settle().await;
        tour.seen.replace(seen);
    }
    open_from_menu(tour, "win.preferences");
    let is_open = || tour.find("language_row").is_some();
    tour.expect("the preferences open", is_open).await;
    open_from_menu(tour, "win.preferences");
    open_from_menu(tour, "win.export");
    tour.choose("language_row", 2).await;
    tour.choose("style_row", 1).await;
    tour.choose("size_row", 2).await;
    tour.choose("format_row", 1).await;
    tour.change("new_color_button", |button: &gtk::ColorDialogButton| {
        button.set_rgba(&gdk::RGBA::GREEN);
    });
    tour.used("new_color_row");
    let font = fixture("../../crates/engine/data/fonts/Figtree-600.ttf");
    choose::answer_next(font.clone());
    tour.click("font_button").await;
    let logo = fixture("golden/film-stop.png");
    choose::answer_next(logo.clone());
    tour.click("logo_button").await;

    let dialog = tour.window.visible_dialog();
    if let Some(dialog) = dialog.and_downcast::<adw::PreferencesDialog>() {
        dialog.set_visible_page_name("data");
        // What switches the pages is of libadwaita.
        tour.used("AdwViewSwitcherButton");
    }
    tour.settle().await;
    tour.write("address_row", "no address").await;
    let address = "http://127.0.0.1:1/{z}/{x}/{y}.png";
    tour.write("address_row", address).await;
    tour.write("nominatim_row", "nominatim.example").await;
    tour.write("nominatim_row", "http://127.0.0.1:1/").await;
    let overpass = "http://127.0.0.1:1/api/interpreter";
    tour.write("overpass_row", overpass).await;
    let network = new_film::network(cache_folder());
    if network.nominatim != "http://127.0.0.1:1" || network.overpass != [overpass] {
        tour.problem("the addresses of the servers are not kept");
    }
    tour.click("sources_row").await;
    let is_asked = || tour.find("cache_button").is_none();
    tour.expect("the page of the sources is open", is_asked)
        .await;
    tour.click("navigation.pop").await;
    tour.click("cache_button").await;
    tour.expect("clearing asks first", || tour.is_question())
        .await;
    tour.answer("cancel").await;
    tour.close_dialog();

    tour.expect("no second dialog was open", || {
        tour.window.visible_dialog().is_none()
    })
    .await;

    // A new film starts with all of it; one that is open does not change.
    let page = tour.window.film_page();
    let has = |settings: &Settings| {
        settings.language == Language::Polish
            && settings.label_style == LabelStyle::Plain
            && settings.color == [0, 255, 0]
            && settings.font.as_ref() == Some(&font)
            && settings.logo.as_ref() == Some(&logo)
    };
    if page.film().is_some_and(|film| has(&film.settings)) {
        tour.problem("the preferences changed the open film");
    }
    tour.window.open(fixture("SLAD.gpx"));
    film_has(tour, "what the preferences say", |settings, _| {
        has(settings)
    })
    .await;
    tour.choose("map_row", 4).await;
    let has_own = || {
        let film = page.film();
        film.is_some_and(|film| film.settings.map == MapKind::Tiles(address.into()))
    };
    tour.expect("the own map is one of the maps", has_own).await;

    open_from_menu(tour, "win.preferences");
    tour.expect("the preferences open again", is_open).await;
    tour.choose("new_map_row", 4).await;
    tour.choose("new_map_row", 0).await;
    tour.click("font_clear").await;
    tour.click("logo_clear").await;
    tour.choose("language_row", 1).await;
    tour.choose("style_row", 0).await;
    tour.choose("size_row", 0).await;
    tour.choose("format_row", 0).await;
    tour.change("new_color_button", |button: &gtk::ColorDialogButton| {
        button.set_rgba(&crate::options_panel::rgba([0xE5, 0x20, 0x2E]));
    });
    tour.close_dialog();
    tour.settle().await;
}

// A film with options that tests/tour.sh gives to the command, too: both
// must make the same frames.
async fn export(tour: &Tour) {
    tour.window.open(fixture("SLAD.gpx"));
    film_is_ready(tour).await;
    tour.click("outro_row").await;
    tour.choose("map_style_row", 1).await;
    open_page(tour, "way_link").await;
    tour.click("counters_row").await;
    tour.click("km_markers_row").await;
    leave_page(tour).await;
    film_is_ready(tour).await;

    let files = tour.file("chosen.txt", "");
    // In a sandbox a file of the system, given to the app as its dialog does.
    let given = env::var_os("GPXFILM_DEBUG_OUTPUT").map(PathBuf::from);
    let output = given.unwrap_or_else(|| files.with_file_name("window.mp4"));
    open_export(tour).await;
    tour.click("cancel_button").await;
    open_export(tour).await;
    choose::answer_next(output.clone());
    tour.click("file_button").await;
    tour.change("size_group", |group: &adw::ToggleGroup| group.set_active(3));
    tour.change("fps_group", |group: &adw::ToggleGroup| group.set_active(1));
    tour.change("quality_scale", |scale: &gtk::Scale| scale.set_value(2.0));
    tour.choose("codec_row", 1).await;
    tour.choose("codec_row", 0).await;
    let dialog = tour.window.visible_dialog().and_downcast::<ExportDialog>();
    let is_known = || dialog.as_ref().is_some_and(ExportDialog::knows_encoders);
    tour.expect("the encoders are known", is_known).await;
    if tour.find("hardware_row").is_some() {
        tour.click("hardware_row").await;
        tour.click("hardware_row").await;
    }
    choose::answer_next(fixture("SLAD.gpx"));
    tour.click("music_button").await;
    tour.click("music_clear").await;
    tour.click("more_row").await;
    tour.write("encoder_row", "libx264").await;
    choose::answer_next(files.with_file_name("slides"));
    tour.click("slides_button").await;
    tour.click("slides_clear").await;
    choose::answer_next(files.with_file_name("slides"));
    tour.click("slides_button").await;
    tour.click("do_export_button").await;

    let page = tour.window.export_page();
    tour.expect("frames are encoded", || page.is_encoding())
        .await;
    tour.expect("the film is made", || !page.is_working()).await;
    if !output.exists() {
        tour.problem("the film is not where it was to be");
    }
    // No app is started for it here.
    for button in ["play_film_button", "show_file_button"] {
        choose::answer_next(output.clone());
        tour.click(button).await;
        if tour.window.visible_dialog().is_some() {
            tour.problem("the film was not opened");
        }
    }
    tour.click("back_button").await;
    if tour.find("export_button").is_none() {
        tour.problem("the film did not come back");
    }

    open_page(tour, "timing_link").await;
    tour.set_number("route_duration_row", 600.0).await;
    leave_page(tour).await;
    film_is_ready(tour).await;
    start_long_export(tour, "stopped").await;
    tour.click("stop_button").await;
    let is_back = || !page.is_working() && tour.find("export_button").is_some();
    tour.expect("the export stops", is_back).await;
}

async fn open_export(tour: &Tour) {
    tour.click("export_button").await;
    let is_open = || tour.find("do_export_button").is_some();
    tour.expect("the choices of the export are shown", is_open)
        .await;
}

// Ten minutes of the route, so that it is not over at once.
async fn start_long_export(tour: &Tour, name: &str) {
    start_export(tour, name).await;
    // The keys still work, and must not start another film.
    open_from_menu(tour, "win.export");
    tour.settle().await;
    if tour.window.visible_dialog().is_some() {
        tour.problem("another export can be started meanwhile");
        tour.close_dialog();
    }
}

// The tests have the terrain for a small film only.
async fn start_export(tour: &Tour, name: &str) {
    open_export(tour).await;
    tour.change("size_group", |group: &adw::ToggleGroup| group.set_active(3));
    // Nothing is chosen yet: the export asks for the file.
    let output = tour.file("chosen.txt", "").with_file_name(name);
    choose::answer_next(output.with_extension("mp4"));
    tour.click("do_export_button").await;
    let page = tour.window.export_page();
    tour.expect("frames are encoded", || page.is_encoding())
        .await;
}

// Closing the window while a film is made asks first. The last answer ends
// the app, also with another dialog open.
pub(super) async fn leave(tour: &Tour) {
    start_long_export(tour, "left").await;
    let page = tour.window.export_page();
    tour.window.close();
    let is_asked = || tour.window.visible_dialog().is_some();
    tour.expect("the question about the export is asked", is_asked)
        .await;
    tour.picture("leaving", About::Window).await;
    tour.answer("go-on").await;
    if !page.is_working() {
        tour.problem("the export did not go on");
    }
    // As Ctrl+Q does.
    let asked = WidgetExt::activate_action(&tour.window, "app.quit", None);
    if asked.is_err() {
        tour.problem("there is no way to quit");
    }
    tour.expect("the question is asked again", is_asked).await;
}
