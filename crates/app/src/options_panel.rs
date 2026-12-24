// SPDX-License-Identifier: GPL-3.0-or-later

//! The options of the film: the most used ones first, the others on pages
//! of their own. The rows themselves keep the values.

use std::path::{Path, PathBuf};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::{gettext, ngettext, pgettext};
use gpxfilm_engine::{
    ColorBy, LabelStyle, MapKind, MapStyle, Scene, Settings, TrackOptions, TrackSummary,
};
use gtk::{gdk, glib};

use crate::choose::{self, shown_path};
use crate::sentences::{kilometres, number};

const MAP_STYLES: [MapStyle; 4] = [
    MapStyle::Natural,
    MapStyle::Night,
    MapStyle::Light,
    MapStyle::Gray,
];
pub(crate) const LABEL_STYLES: [LabelStyle; 3] =
    [LabelStyle::Strong, LabelStyle::Plain, LabelStyle::Badges];
const COLORS_BY: [Option<ColorBy>; 5] = [
    None,
    Some(ColorBy::Slope),
    Some(ColorBy::Speed),
    Some(ColorBy::HeartRate),
    Some(ColorBy::Elevation),
];
// The least time the labels of the intro may stay.
const LEAST_LABEL_S: f64 = 0.5;

mod imp {
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::sync::LazyLock;

    use adw::subclass::prelude::*;
    use glib::subclass::Signal;
    use gtk::prelude::*;
    use gtk::{TemplateChild, glib};

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/me/bojanowski/Gpxfilm/options-panel.ui")]
    pub(crate) struct OptionsPanel {
        #[template_child]
        pub(super) navigation: TemplateChild<adw::NavigationView>,
        #[template_child]
        pub(super) title_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub(super) subtitle_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub(super) map_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) map_style_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) color_button: TemplateChild<gtk::ColorDialogButton>,
        #[template_child]
        pub(super) intro_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) outro_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) photos_link: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub(super) track_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) keep_times_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) distance_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) ascent_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) time_zone_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub(super) flight_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) region_label_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) intro_peaks_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) intro_places_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) radius_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) route_label_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) end_elevation_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) end_names_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) places_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) peaks_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) background_names_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) label_style_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) label_size_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) name_languages_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub(super) label_file_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub(super) label_file_clear: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) label_file_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) names_group: TemplateChild<adw::PreferencesGroup>,
        #[template_child]
        pub(super) names_box: TemplateChild<adw::WrapBox>,
        #[template_child]
        pub(super) color_by_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) km_markers_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) stops_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) counters_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) heart_rate_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) minimap_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) sunlight_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) photos_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub(super) photos_clear: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) photos_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) photo_duration_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) photo_limit_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) photo_offset_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) route_duration_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub(super) outro_duration_row: TemplateChild<adw::SpinRow>,
        // Whether the rows are being filled, which is no change by the user.
        pub(super) filling: Cell<bool>,
        // The address of tiles of the user, one of the maps when it is set.
        pub(super) own_map: RefCell<String>,
        pub(super) photos: RefCell<Option<PathBuf>>,
        pub(super) label_file: RefCell<Option<PathBuf>>,
        pub(super) renamed: RefCell<Vec<(String, String)>>,
        pub(super) skipped: RefCell<Vec<String>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for OptionsPanel {
        const NAME: &'static str = "GpxfilmOptionsPanel";
        type Type = super::OptionsPanel;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for OptionsPanel {
        fn signals() -> &'static [Signal] {
            // The user changed an option. The name of the moment of the film
            // that shows it best comes with it, or an empty text.
            static SIGNALS: LazyLock<Vec<Signal>> = LazyLock::new(|| {
                vec![
                    Signal::builder("changed")
                        .param_types([String::static_type()])
                        .build(),
                ]
            });
            &SIGNALS
        }

        fn constructed(&self) {
            self.parent_constructed();
            self.obj().hear_rows();
        }
    }

    impl WidgetImpl for OptionsPanel {}
    impl BinImpl for OptionsPanel {}
}

glib::wrapper! {
    pub(crate) struct OptionsPanel(ObjectSubclass<imp::OptionsPanel>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl OptionsPanel {
    pub(crate) fn connect_changed(&self, changed: impl Fn(&str) + 'static) {
        self.connect_closure(
            "changed",
            false,
            glib::closure_local!(move |_: &Self, moment: &str| changed(moment)),
        );
    }

    fn changed(&self, moment: &str) {
        if !self.imp().filling.get() {
            self.emit_by_name::<()>("changed", &[&moment]);
        }
    }

    /// Calls `shown` with the tag of each page the panel goes to.
    pub(crate) fn connect_page_shown(&self, shown: impl Fn(&str) + 'static) {
        let navigation = &self.imp().navigation;
        navigation.connect_visible_page_notify(move |navigation| {
            let page = navigation.visible_page();
            shown(page.and_then(|page| page.tag()).as_deref().unwrap_or(""));
        });
    }

    fn hear_rows(&self) {
        let imp = self.imp();
        // The moment of the intro each of its options is seen in.
        let (region, last, route) = ("region_peaks", "intro_last", "route_first");
        for (row, moment) in [
            (&imp.distance_row, ""),
            (&imp.ascent_row, ""),
            (&imp.flight_row, region),
            (&imp.region_label_row, region),
            (&imp.intro_peaks_row, region),
            (&imp.intro_places_row, region),
            (&imp.radius_row, region),
            (&imp.route_label_row, last),
            (&imp.places_row, ""),
            (&imp.peaks_row, ""),
            (&imp.label_size_row, ""),
            (&imp.stops_row, ""),
            (&imp.photo_duration_row, ""),
            (&imp.photo_limit_row, ""),
            (&imp.photo_offset_row, ""),
            (&imp.route_duration_row, ""),
            (&imp.outro_duration_row, ""),
        ] {
            row.connect_value_notify(glib::clone!(
                #[weak(rename_to = panel)]
                self,
                move |_| panel.changed(moment)
            ));
        }
        for (row, moment) in [
            (&imp.intro_row, ""),
            (&imp.outro_row, ""),
            (&imp.keep_times_row, ""),
            (&imp.end_elevation_row, route),
            (&imp.end_names_row, route),
            (&imp.background_names_row, ""),
            (&imp.km_markers_row, ""),
            (&imp.counters_row, ""),
            (&imp.heart_rate_row, ""),
            (&imp.minimap_row, ""),
            (&imp.sunlight_row, ""),
        ] {
            row.connect_active_notify(glib::clone!(
                #[weak(rename_to = panel)]
                self,
                move |_| panel.changed(moment)
            ));
        }
        for row in [
            &imp.map_row,
            &imp.map_style_row,
            &imp.track_row,
            &imp.label_style_row,
            &imp.color_by_row,
        ] {
            row.connect_selected_notify(glib::clone!(
                #[weak(rename_to = panel)]
                self,
                move |_| panel.changed("")
            ));
        }
        for row in [&imp.title_row, &imp.subtitle_row] {
            row.connect_changed(glib::clone!(
                #[weak(rename_to = panel)]
                self,
                move |_| panel.changed("")
            ));
        }
        for row in [&imp.time_zone_row, &imp.name_languages_row] {
            row.connect_apply(glib::clone!(
                #[weak(rename_to = panel)]
                self,
                move |_| panel.changed("")
            ));
        }
        imp.color_button.connect_rgba_notify(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| panel.changed("")
        ));
        for row in [
            &imp.region_label_row,
            &imp.route_label_row,
            &imp.distance_row,
            &imp.ascent_row,
        ] {
            zero_is_auto(row);
        }
        for row in [
            &imp.distance_row,
            &imp.flight_row,
            &imp.region_label_row,
            &imp.route_label_row,
            &imp.label_size_row,
            &imp.photo_duration_row,
            &imp.route_duration_row,
            &imp.outro_duration_row,
        ] {
            writes_as_the_language(row);
        }
        self.hear_files();
    }

    fn hear_files(&self) {
        let imp = self.imp();
        imp.photos_button.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| {
                glib::spawn_future_local(async move { panel.choose_photos().await });
            }
        ));
        imp.photos_clear.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| panel.set_photos(None)
        ));
        imp.label_file_button.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| {
                glib::spawn_future_local(async move { panel.choose_label_file().await });
            }
        ));
        imp.label_file_clear.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| panel.set_label_file(None)
        ));
    }

    async fn choose_photos(&self) {
        let title = gettext("Choose a Photo Folder");
        if let Some(folder) = choose::folder(self, &title).await {
            self.set_photos(Some(folder));
        }
    }

    async fn choose_label_file(&self) {
        let title = gettext("Choose a Label File");
        if let Some(file) = choose::file(self, &title, None).await {
            self.set_label_file(Some(file));
        }
    }

    fn set_photos(&self, folder: Option<PathBuf>) {
        let imp = self.imp();
        let without = gettext("No photos");
        show_file(
            &imp.photos_row,
            &imp.photos_clear,
            folder.as_deref(),
            &without,
        );
        imp.photos_link
            .set_subtitle(&imp.photos_row.subtitle().unwrap_or_default());
        imp.photos.replace(folder);
        self.changed("");
    }

    fn set_label_file(&self, file: Option<PathBuf>) {
        let imp = self.imp();
        let without = gettext("A text file with one label per line");
        show_file(
            &imp.label_file_row,
            &imp.label_file_clear,
            file.as_deref(),
            &without,
        );
        imp.label_file.replace(file);
        self.changed("");
    }

    /// Fills the rows for a new film. `own_map` is the address of tiles of
    /// the user, or empty.
    pub(crate) fn fill(&self, settings: &Settings, own_map: &str) {
        let imp = self.imp();
        imp.filling.set(true);
        imp.navigation.pop_to_tag("main");
        imp.own_map.replace(own_map.to_owned());
        imp.map_row.set_model(Some(&map_names(own_map)));
        imp.map_row.set_selected(map_index(&settings.map));
        imp.map_style_row
            .set_selected(place_in(&MAP_STYLES, &settings.map_style));
        imp.color_button.set_rgba(&rgba(settings.color));
        imp.title_row.set_text("");
        imp.subtitle_row.set_text("");
        imp.intro_row.set_active(settings.intro);
        imp.outro_row.set_active(settings.outro);

        imp.track_row.set_visible(false);
        imp.track_row.set_model(None::<&gtk::StringList>);
        imp.keep_times_row.set_active(false);
        imp.distance_row.set_value(0.0);
        imp.ascent_row.set_value(0.0);
        imp.time_zone_row.set_text("");

        imp.flight_row.set_value(settings.intro_duration_s);
        let label_s = |label_s: Option<f64>| label_s.unwrap_or(0.0);
        imp.region_label_row
            .set_value(label_s(settings.intro_region_label_s));
        imp.route_label_row
            .set_value(label_s(settings.intro_route_label_s));
        imp.intro_peaks_row.set_value(settings.intro_peaks as f64);
        imp.intro_places_row.set_value(settings.intro_places as f64);
        imp.radius_row.set_value(settings.intro_radius_km);
        imp.end_elevation_row.set_active(settings.end_elevation);
        imp.end_names_row.set_active(settings.end_names);

        imp.places_row.set_value(settings.places as f64);
        imp.peaks_row.set_value(settings.peaks as f64);
        imp.background_names_row
            .set_active(settings.background_names);
        imp.label_style_row
            .set_selected(place_in(&LABEL_STYLES, &settings.label_style));
        imp.label_size_row.set_value(settings.label_size);
        imp.name_languages_row.set_text("");
        imp.renamed.take();
        imp.skipped.take();
        imp.names_group.set_visible(false);

        imp.color_by_row
            .set_selected(place_in(&COLORS_BY, &settings.color_by));
        imp.km_markers_row.set_active(settings.km_markers);
        imp.stops_row.set_value(settings.stop_minutes);
        imp.counters_row.set_active(settings.counters);
        imp.heart_rate_row.set_active(true);
        imp.minimap_row.set_active(settings.minimap);
        imp.sunlight_row.set_active(settings.sunlight);

        imp.photo_duration_row.set_value(settings.photo_duration_s);
        imp.photo_limit_row.set_value(settings.photo_limit as f64);
        imp.photo_offset_row.set_value(settings.photo_offset_s);
        imp.route_duration_row.set_value(settings.route_duration_s);
        imp.outro_duration_row.set_value(settings.outro_duration_s);
        self.set_photos(None);
        self.set_label_file(None);
        imp.filling.set(false);
    }

    /// `settings` with what the rows say.
    pub(crate) fn settings(&self, settings: Settings) -> Settings {
        let imp = self.imp();
        let text = |row: &adw::EntryRow| {
            Some(row.text().trim().to_owned()).filter(|text| !text.is_empty())
        };
        let count = |row: &adw::SpinRow| row.value().round() as usize;
        let label_s =
            |row: &adw::SpinRow| (row.value() > 0.0).then_some(row.value().max(LEAST_LABEL_S));
        let languages = imp.name_languages_row.text();
        let languages = languages.split([',', ' ']).map(str::trim);
        Settings {
            title: text(&imp.title_row),
            subtitle: text(&imp.subtitle_row),
            map: self.map(),
            map_style: MAP_STYLES[imp.map_style_row.selected() as usize],
            color: rgb(&imp.color_button.rgba()),
            intro: imp.intro_row.is_active(),
            outro: imp.outro_row.is_active(),
            time_zone: text(&imp.time_zone_row),
            intro_duration_s: imp.flight_row.value(),
            intro_region_label_s: label_s(&imp.region_label_row),
            intro_route_label_s: label_s(&imp.route_label_row),
            intro_peaks: count(&imp.intro_peaks_row),
            intro_places: count(&imp.intro_places_row),
            intro_radius_km: imp.radius_row.value(),
            end_elevation: imp.end_elevation_row.is_active(),
            end_names: imp.end_names_row.is_active(),
            places: count(&imp.places_row),
            peaks: count(&imp.peaks_row),
            background_names: imp.background_names_row.is_active(),
            label_style: LABEL_STYLES[imp.label_style_row.selected() as usize],
            // The steps of the row add up to 0.7999….
            label_size: (imp.label_size_row.value() * 10.0).round() / 10.0,
            name_languages: languages
                .filter(|code| !code.is_empty())
                .map(str::to_owned)
                .collect(),
            renamed: imp.renamed.borrow().clone(),
            skipped: imp.skipped.borrow().clone(),
            label_file: imp.label_file.borrow().clone(),
            color_by: COLORS_BY[imp.color_by_row.selected() as usize],
            km_markers: imp.km_markers_row.is_active(),
            stop_minutes: imp.stops_row.value(),
            counters: imp.counters_row.is_active(),
            minimap: imp.minimap_row.is_active(),
            sunlight: imp.sunlight_row.is_active(),
            photos: imp.photos.borrow().clone(),
            photo_duration_s: imp.photo_duration_row.value(),
            photo_limit: count(&imp.photo_limit_row),
            photo_offset_s: imp.photo_offset_row.value(),
            route_duration_s: imp.route_duration_row.value(),
            outro_duration_s: imp.outro_duration_row.value(),
            ..settings
        }
    }

    fn map(&self) -> MapKind {
        match self.imp().map_row.selected() {
            0 => MapKind::Terrain,
            1 => MapKind::Topo,
            2 => MapKind::Satellite,
            3 => MapKind::Aerial,
            _ => MapKind::Tiles(self.imp().own_map.borrow().clone()),
        }
    }

    /// How the file is read as a track.
    pub(crate) fn track_options(&self) -> TrackOptions {
        let imp = self.imp();
        let above_zero = |row: &adw::SpinRow| Some(row.value()).filter(|value| *value > 0.0);
        // The first item joins the tracks that touch. A row without a model
        // has nothing selected.
        let track = Some(imp.track_row.selected() as usize)
            .filter(|&at| at > 0 && imp.track_row.model().is_some());
        TrackOptions {
            keep_times: imp.keep_times_row.is_active(),
            track,
            distance_km: above_zero(&imp.distance_row),
            ascent_m: above_zero(&imp.ascent_row),
            no_heart_rate: !imp.heart_rate_row.is_active(),
        }
    }

    /// The tracks of a file that has several, to choose one of them.
    pub(crate) fn set_tracks(&self, tracks: &[TrackSummary]) {
        let row = &self.imp().track_row;
        if row.model().is_some() {
            return;
        }
        let names = gtk::StringList::new(&[&gettext("All Connected")]);
        for (track, at) in tracks.iter().zip(1..) {
            let name = track.name.clone().unwrap_or_else(|| gettext("Unnamed"));
            let length = kilometres(track.length_km * 1000.0);
            names.append(&format!("{at}. {name} – {length}"));
        }
        self.imp().filling.set(true);
        row.set_model(Some(&names));
        row.set_visible(true);
        self.imp().filling.set(false);
    }

    /// The title of the track, as the user may change it.
    pub(crate) fn set_title(&self, title: &str) {
        self.imp().filling.set(true);
        self.imp().title_row.set_text(title);
        self.imp().filling.set(false);
    }

    /// What the engine found for the film.
    pub(crate) fn show_scene(&self, scene: &Scene) {
        let imp = self.imp();
        let about = imp.photos.borrow().as_deref().map(|folder| {
            let count = scene.photo_count();
            let matched = ngettext("{n} matched", "{n} matched", count as u32);
            let matched = matched.replace("{n}", &count.to_string());
            format!("{} · {matched}", shown_path(folder))
        });
        if let Some(about) = about {
            for row in [&imp.photos_row, &imp.photos_link] {
                row.set_subtitle(&glib::markup_escape_text(&about));
            }
        }
        // Translators: a hut or another place and how far it is, as in
        // “Rifugio Auronzo, 120 m from the start”.
        let near = gettext("{place}, {distance} m from the start");
        let place = scene.start_place().map(|(place, off_m)| {
            let near = near.replace("{distance}", &number(off_m, 0));
            near.replace("{place}", place)
        });
        let place = place.unwrap_or_else(|| gettext("None near the start"));
        imp.end_names_row
            .set_subtitle(&glib::markup_escape_text(&place));
        self.show_names(scene);
    }

    // The labels of the film, each a button that opens what can be done
    // with it.
    fn show_names(&self, scene: &Scene) {
        let imp = self.imp();
        imp.names_box.remove_all();
        let places = scene.places().iter().map(|place| place.name.as_str());
        let peaks = scene.peaks().iter().map(String::as_str);
        for name in places.chain(peaks) {
            imp.names_box.append(&self.name_button(name, false));
        }
        for name in imp.skipped.borrow().iter() {
            imp.names_box.append(&self.name_button(name, true));
        }
        imp.names_group
            .set_visible(imp.names_box.first_child().is_some());
    }

    fn name_button(&self, name: &str, is_skipped: bool) -> gtk::MenuButton {
        let label = gtk::Label::new(Some(name));
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        if is_skipped {
            label.add_css_class("dimmed");
        }
        let button = gtk::MenuButton::builder()
            .name("name_button")
            .child(&label)
            .build();
        let choices = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let popover = gtk::Popover::builder().child(&choices).build();
        button.set_popover(Some(&popover));
        // The film knows the name of the map, the label may have a new one.
        let renamed = self.imp().renamed.borrow();
        let known = renamed.iter().find(|(_, new)| new == name);
        let original = known.map_or(name, |(original, _)| original).to_owned();
        if is_skipped {
            let restore = gtk::Button::builder()
                .name("name_restore")
                .label(gettext("Show on the Map"))
                .build();
            restore.connect_clicked(glib::clone!(
                #[weak(rename_to = panel)]
                self,
                #[weak]
                popover,
                move |_| {
                    popover.popdown();
                    let skipped = &panel.imp().skipped;
                    skipped.borrow_mut().retain(|name| *name != original);
                    panel.changed("");
                }
            ));
            choices.append(&restore);
            return button;
        }
        let entry = gtk::Entry::builder().name("name_entry").text(name).build();
        entry.update_property(&[gtk::accessible::Property::Label(&gettext(
            "Name on the film",
        ))]);
        entry.connect_activate(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            #[weak]
            popover,
            #[strong]
            original,
            move |entry| {
                popover.popdown();
                panel.rename(&original, entry.text().trim());
            }
        ));
        let rename = gtk::Button::builder()
            .name("name_rename")
            .label(gettext("Rename"))
            .build();
        rename.connect_clicked(glib::clone!(
            #[weak]
            entry,
            move |_| entry.emit_activate()
        ));
        let skip = gtk::Button::builder()
            .name("name_skip")
            .label(gettext("Leave Out"))
            .build();
        skip.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            #[weak]
            popover,
            move |_| {
                popover.popdown();
                panel.imp().skipped.borrow_mut().push(original.clone());
                panel.changed("");
            }
        ));
        choices.append(&entry);
        choices.append(&rename);
        choices.append(&skip);
        button
    }

    // An empty name gives the one of the map back.
    fn rename(&self, original: &str, new: &str) {
        let mut renamed = self.imp().renamed.borrow_mut();
        renamed.retain(|(name, _)| name != original);
        if !new.is_empty() && new != original {
            renamed.push((original.to_owned(), new.to_owned()));
        }
        drop(renamed);
        self.changed("");
    }
}

// The names of the maps, that of the user last.
pub(crate) fn map_names(own_map: &str) -> gtk::StringList {
    let names = [
        gettext("Terrain"),
        gettext("Hiking Map"),
        gettext("Satellite Imagery"),
        gettext("Aerial Photos"),
    ];
    let names = names.each_ref().map(String::as_str);
    let list = gtk::StringList::new(&names);
    if !own_map.is_empty() {
        list.append(&pgettext("background", "Custom Map"));
    }
    list
}

pub(crate) fn map_index(map: &MapKind) -> u32 {
    match map {
        MapKind::Terrain => 0,
        MapKind::Topo => 1,
        MapKind::Satellite => 2,
        MapKind::Aerial => 3,
        MapKind::Tiles(_) => 4,
    }
}

pub(crate) fn place_in<T: PartialEq>(all: &[T], one: &T) -> u32 {
    let place = all.iter().position(|other| other == one);
    place.unwrap_or(0) as u32
}

pub(crate) fn rgba([red, green, blue]: [u8; 3]) -> gdk::RGBA {
    let share = |value: u8| f32::from(value) / 255.0;
    gdk::RGBA::new(share(red), share(green), share(blue), 1.0)
}

pub(crate) fn rgb(color: &gdk::RGBA) -> [u8; 3] {
    [color.red(), color.green(), color.blue()].map(|share| (share * 255.0).round() as u8)
}

/// Shows the file or the folder of a row, or what goes without one.
pub(crate) fn show_file(
    row: &adw::ActionRow,
    clear: &gtk::Button,
    file: Option<&Path>,
    without: &str,
) {
    let about = file.map_or_else(|| without.to_owned(), shown_path);
    row.set_subtitle(&glib::markup_escape_text(&about));
    clear.set_visible(file.is_some());
}

// GTK writes the decimal separator of the locale of the numbers, which need
// not be that of the language of the window. Both are read back.
fn writes_as_the_language(row: &adw::SpinRow) {
    row.connect_output(|row| {
        let text = number(row.value(), row.digits() as usize);
        if row.text() != text {
            row.set_text(&text);
        }
        true
    });
    row.connect_input(|row| Some(row.text().trim().replace(',', ".").parse().map_err(|_| ())));
    row.update();
}

// Has a row write a word in place of 0, and read it back.
fn zero_is_auto(row: &adw::SpinRow) {
    // Translators: in place of a number that the app finds itself. There is
    // room for some six letters.
    let auto = gettext("Auto");
    let said = auto.clone();
    row.connect_output(move |row| {
        if row.value() > 0.0 {
            return false;
        }
        if row.text() != said {
            row.set_text(&said);
        }
        true
    });
    row.connect_input(move |row| (row.text() == auto).then_some(Ok(0.0)));
    row.update();
}
