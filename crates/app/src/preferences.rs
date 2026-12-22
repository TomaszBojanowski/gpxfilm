// SPDX-License-Identifier: GPL-3.0-or-later

//! The dialog with what a new film starts with, and with the maps and data
//! of all films.

use std::fs;
use std::io;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::{gettext, ngettext};
use gpxfilm_engine::{Settings, SourceCheck, check_sources};
use gtk::{gio, glib};

use crate::choose;
use crate::config::{BASE_ID, cache_folder};
use crate::export_dialog::{CODECS, SIZES};
use crate::new_film::{self, LANGUAGES, MAPS, STYLES, keep, keep_path, own_map};
use crate::options_panel::{map_index, map_names, place_in, rgb, rgba, show_file};
use crate::sentences::with_unit;

const FONTS: &[&str] = &["ttf", "otf"];
const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp"];

// A server that was asked: its name and why it gave no answer.
struct Asked {
    name: String,
    failure: Option<String>,
}

mod imp {
    use std::cell::RefCell;

    use adw::subclass::prelude::*;
    use gtk::{TemplateChild, glib};

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/me/bojanowski/Gpxfilm/preferences.ui")]
    pub(crate) struct Preferences {
        #[template_child]
        pub(super) language_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) style_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) size_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) format_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) new_map_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) new_color_button: TemplateChild<gtk::ColorDialogButton>,
        #[template_child]
        pub(super) font_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub(super) font_clear: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) logo_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub(super) logo_clear: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) address_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub(super) nominatim_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub(super) overpass_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub(super) cache_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub(super) cache_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) sources_page: TemplateChild<adw::NavigationPage>,
        #[template_child]
        pub(super) sources_group: TemplateChild<adw::PreferencesGroup>,
        #[template_child]
        pub(super) sources_spinner: TemplateChild<adw::Spinner>,

        // The rows of the last check of the sources.
        pub(super) asked: RefCell<Vec<adw::ActionRow>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Preferences {
        const NAME: &'static str = "GpxfilmPreferences";
        type Type = super::Preferences;
        type ParentType = adw::PreferencesDialog;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            class.bind_template_instance_callbacks();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for Preferences {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().fill();
        }
    }

    impl WidgetImpl for Preferences {}
    impl AdwDialogImpl for Preferences {}
    impl PreferencesDialogImpl for Preferences {}
}

glib::wrapper! {
    pub(crate) struct Preferences(ObjectSubclass<imp::Preferences>)
        @extends adw::PreferencesDialog, adw::Dialog, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget,
            gtk::ShortcutManager;
}

#[gtk::template_callbacks]
impl Preferences {
    pub(crate) fn new() -> Self {
        glib::Object::new()
    }

    fn fill(&self) {
        let imp = self.imp();
        let same = gettext("Same as the App");
        // The names of languages are not translated.
        let languages = gtk::StringList::new(&[&same, "English", "Polski"]);
        imp.language_row.set_model(Some(&languages));
        keep_choice(&imp.language_row, "film-language", &LANGUAGES);
        keep_choice(&imp.style_row, "label-style", &STYLES);
        let sizes = SIZES.map(|(name, ..)| name);
        keep_choice(&imp.size_row, "film-size", &sizes);
        let codecs = CODECS.map(|(name, _)| name);
        keep_choice(&imp.format_row, "film-codec", &codecs);
        imp.new_map_row.set_model(Some(&map_names(&own_map())));
        keep_choice(&imp.new_map_row, "map", &MAPS);

        let usual = Settings::default();
        let film = new_film::settings(usual.size, usual.fps);
        imp.new_color_button.set_rgba(&rgba(film.color));
        imp.new_color_button.connect_rgba_notify(|button| {
            keep("route-color", &new_film::color_text(rgb(&button.rgba())));
        });
        self.show_font(film.font.as_deref());
        self.show_logo(film.logo.as_deref());
        imp.address_row.set_text(&own_map());
        let kept = gio::Settings::new(BASE_ID);
        imp.nominatim_row
            .set_text(&kept.string("nominatim-address"));
        imp.overpass_row.set_text(&kept.string("overpass-address"));
        self.show_cache_size();
    }

    fn show_font(&self, font: Option<&Path>) {
        let imp = self.imp();
        let without = gettext("Built-In");
        show_file(&imp.font_row, &imp.font_clear, font, &without);
    }

    fn show_logo(&self, logo: Option<&Path>) {
        let imp = self.imp();
        let without = gettext("No Logo");
        show_file(&imp.logo_row, &imp.logo_clear, logo, &without);
    }

    #[template_callback]
    async fn on_font(&self) {
        let title = gettext("Choose a Typeface");
        let kinds = (gettext("Typefaces"), FONTS);
        if let Some(font) = choose::file(self, &title, Some(kinds)).await {
            keep_path("title-font", Some(&font));
            self.show_font(Some(&font));
        }
    }

    #[template_callback]
    fn on_no_font(&self) {
        keep_path("title-font", None);
        self.show_font(None);
    }

    #[template_callback]
    async fn on_logo(&self) {
        let title = gettext("Choose a Logo");
        let kinds = (gettext("Pictures"), PICTURES);
        if let Some(logo) = choose::file(self, &title, Some(kinds)).await {
            keep_path("logo", Some(&logo));
            self.show_logo(Some(&logo));
        }
    }

    #[template_callback]
    fn on_no_logo(&self) {
        keep_path("logo", None);
        self.show_logo(None);
    }

    #[template_callback]
    fn on_address(&self) {
        let imp = self.imp();
        let address = imp.address_row.text();
        let address = address.trim();
        if !is_usable(address) {
            imp.address_row.add_css_class("error");
            let why = gettext("The address needs {z}, {x} and {y}, or {bbox}");
            self.add_toast(adw::Toast::new(&why));
            return;
        }
        imp.address_row.remove_css_class("error");
        keep("tile-address", address);
        // The own map comes to the list or leaves it.
        let usual = Settings::default();
        let film = new_film::settings(usual.size, usual.fps);
        imp.new_map_row.set_model(Some(&map_names(address)));
        imp.new_map_row.set_selected(map_index(&film.map));
    }

    #[template_callback]
    fn on_nominatim(&self) {
        self.keep_server(&self.imp().nominatim_row, "nominatim-address");
    }

    #[template_callback]
    fn on_overpass(&self) {
        self.keep_server(&self.imp().overpass_row, "overpass-address");
    }

    fn keep_server(&self, row: &adw::EntryRow, key: &str) {
        let address = row.text();
        let address = address.trim().trim_end_matches('/');
        if is_server(address) {
            row.remove_css_class("error");
            keep(key, address);
        } else {
            row.add_css_class("error");
            let why = gettext("The address needs to start with https:// or http://");
            self.add_toast(adw::Toast::new(&why));
        }
    }

    fn show_cache_size(&self) {
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = dialog)]
            self,
            async move {
                // There may be thousands of files.
                let bytes = gio::spawn_blocking(|| size_of_folder(&cache_folder())).await;
                let imp = dialog.imp();
                if let Ok(bytes) = bytes {
                    let size = with_unit(bytes as f64 / 1e6, 0, "MB");
                    imp.cache_row.set_subtitle(&size);
                    imp.cache_button.set_sensitive(bytes > 0);
                }
            }
        ));
    }

    #[template_callback]
    async fn on_clear(&self) {
        let question = adw::AlertDialog::new(
            Some(&gettext("Clear the Downloads?")),
            Some(&gettext(
                "The maps and data are downloaded again when a film needs them.",
            )),
        );
        question.add_response("cancel", &gettext("_Cancel"));
        question.add_response("clear", &gettext("Cl_ear"));
        question.set_response_appearance("clear", adw::ResponseAppearance::Destructive);
        question.set_close_response("cancel");
        if question.choose_future(Some(self)).await != "clear" {
            return;
        }
        let cleared = gio::spawn_blocking(|| match fs::remove_dir_all(cache_folder()) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        });
        if !matches!(cleared.await, Ok(Ok(()))) {
            let failed = gettext("Not all of the downloads could be cleared");
            self.add_toast(adw::Toast::new(&failed));
        }
        self.show_cache_size();
    }

    // Asks the servers on a thread, as long as the page is open.
    #[template_callback]
    async fn on_sources(&self) {
        let imp = self.imp();
        for row in imp.asked.take() {
            imp.sources_group.remove(&row);
        }
        imp.sources_group.set_title("");
        imp.sources_spinner.set_visible(true);
        self.push_subpage(&*imp.sources_page);
        let is_open = Arc::new(AtomicBool::new(true));
        let left = Arc::clone(&is_open);
        let hidden = imp
            .sources_page
            .connect_hidden(move |_| left.store(false, Ordering::Relaxed));
        let (tell, told) = async_channel::unbounded();
        thread::spawn(move || ask_sources(&tell, &is_open));
        let (mut count, mut failed) = (0, 0);
        while let Ok(asked) = told.recv().await {
            count += 1;
            failed += u32::from(asked.failure.is_some());
            let all = ngettext("{n} server asked", "{n} servers asked", count);
            let all = all.replace("{n}", &count.to_string());
            let silent = gettext("{n} without an answer").replace("{n}", &failed.to_string());
            imp.sources_group.set_title(&format!("{all}, {silent}"));
            self.add_asked(&asked);
        }
        imp.sources_page.disconnect(hidden);
        imp.sources_spinner.set_visible(false);
    }

    fn add_asked(&self, asked: &Asked) {
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&asked.name))
            .build();
        let icon = if let Some(why) = &asked.failure {
            row.set_subtitle(&glib::markup_escape_text(why));
            "dialog-warning-symbolic"
        } else {
            "object-select-symbolic"
        };
        row.add_prefix(&gtk::Image::from_icon_name(icon));
        self.imp().sources_group.add(&row);
        self.imp().asked.borrow_mut().push(row);
    }
}

fn is_usable(address: &str) -> bool {
    let has = |part: &str| address.contains(part);
    address.is_empty() || has("://") && (has("{bbox}") || has("{z}") && has("{x}") && has("{y}"))
}

fn is_server(address: &str) -> bool {
    address.is_empty() || address.starts_with("https://") || address.starts_with("http://")
}

fn ask_sources(tell: &async_channel::Sender<Asked>, is_open: &AtomicBool) {
    // An empty folder, so that every answer comes from its server. When the
    // app ends meanwhile it stays, and goes away with the other downloads.
    let folder = cache_folder().join(format!("check-{}", glib::monotonic_time()));
    check_sources(&new_film::network(folder.clone()), |check: &SourceCheck| {
        // "terrain: tiles.mapterhorn.com"
        let named = check.name.split_once(": ");
        let server = named.map_or(check.name.as_str(), |(_, server)| server);
        let asked = Asked {
            name: server.to_owned(),
            failure: check.result.as_ref().err().cloned(),
        };
        let is_heard = tell.send_blocking(asked).is_ok();
        if is_heard && is_open.load(Ordering::Relaxed) {
            ControlFlow::Continue(())
        } else {
            ControlFlow::Break(())
        }
    });
    if let Err(error) = fs::remove_dir_all(&folder)
        && error.kind() != io::ErrorKind::NotFound
    {
        glib::g_warning!("gpxfilm", "cannot remove {}: {error}", folder.display());
    }
}

// Shows the choice the settings have, and keeps a new one.
fn keep_choice(row: &adw::ComboRow, key: &'static str, names: &[&'static str]) {
    let chosen = gio::Settings::new(BASE_ID).string(key);
    row.set_selected(place_in(names, &chosen.as_str()));
    let names = names.to_vec();
    row.connect_selected_notify(move |row| {
        if let Some(name) = names.get(row.selected() as usize) {
            keep(key, name);
        }
    });
}

// The bytes of all the files in a folder; a folder that is not there has
// none.
fn size_of_folder(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.metadata() {
            Ok(about) if about.is_dir() => size_of_folder(&entry.path()),
            Ok(about) => about.len(),
            Err(_) => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::is_usable;

    #[test]
    fn an_address_of_a_map_names_the_place() {
        assert!(is_usable(""));
        assert!(is_usable("https://tiles.example/{z}/{x}/{y}.png"));
        assert!(is_usable("https://wms.example?bbox={bbox}"));
        assert!(!is_usable("https://tiles.example/{z}/{x}.png"));
        assert!(!is_usable("{z}/{x}/{y}"));
    }
}
