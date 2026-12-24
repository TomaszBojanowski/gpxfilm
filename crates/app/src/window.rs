// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;
use std::sync::Arc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::{gdk, gio, glib};

use crate::choose;
use crate::export_dialog::ExportDialog;
use crate::recent::Recent;

mod imp {
    use std::cell::Cell;

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::{TemplateChild, gio, glib};

    use crate::config::{APP_ID, BASE_ID, is_development};
    use crate::export_page::ExportPage;
    use crate::film_page::FilmPage;
    use crate::preferences::Preferences;

    #[derive(gtk::CompositeTemplate)]
    #[template(resource = "/me/bojanowski/Gpxfilm/window.ui")]
    pub(crate) struct GpxfilmWindow {
        #[template_child]
        pub(super) pages: TemplateChild<gtk::Stack>,
        #[template_child]
        pub(super) main_menu: TemplateChild<gio::Menu>,
        #[template_child]
        pub(super) status_page: TemplateChild<adw::StatusPage>,
        #[template_child]
        pub(super) recent_group: TemplateChild<adw::PreferencesGroup>,
        #[template_child]
        pub(super) recent_list: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub(super) film_page: TemplateChild<FilmPage>,
        #[template_child]
        pub(super) export_page: TemplateChild<ExportPage>,
        // The app ends when the export has stopped.
        pub(super) leaving: Cell<bool>,
        // Whether the user is asked about that.
        pub(super) asking: Cell<bool>,
        settings: gio::Settings,
    }

    impl Default for GpxfilmWindow {
        fn default() -> Self {
            Self {
                pages: TemplateChild::default(),
                main_menu: TemplateChild::default(),
                status_page: TemplateChild::default(),
                recent_group: TemplateChild::default(),
                recent_list: TemplateChild::default(),
                film_page: TemplateChild::default(),
                export_page: TemplateChild::default(),
                leaving: Cell::default(),
                asking: Cell::default(),
                settings: gio::Settings::new(BASE_ID),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for GpxfilmWindow {
        const NAME: &'static str = "GpxfilmWindow";
        type Type = super::GpxfilmWindow;
        type ParentType = adw::ApplicationWindow;

        fn class_init(class: &mut Self::Class) {
            FilmPage::ensure_type();
            ExportPage::ensure_type();
            class.bind_template();
            class.bind_template_instance_callbacks();
            class.install_action_async("win.open", None, async |window, _, _| {
                window.choose_gpx().await;
            });
            class.install_action("win.show-start", None, |window, _, _| {
                window.show_recent();
                window.imp().pages.set_visible_child_name("start");
            });
            class.install_action("win.show-film", None, |window, _, _| {
                window.imp().pages.set_visible_child_name("film");
            });
            class.install_action("win.preferences", None, |window, _, _| {
                if window.is_free() {
                    Preferences::new().present(Some(window));
                }
            });
            class.install_action("win.export", None, |window, _, _| window.show_export());
            class.install_action("win.toggle-options", None, |window, _, _| {
                window.imp().film_page.toggle_options();
            });
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for GpxfilmWindow {
        fn constructed(&self) {
            self.parent_constructed();
            let window = self.obj();
            if is_development() {
                window.add_css_class("devel");
            }
            for (key, property) in [
                ("window-width", "default-width"),
                ("window-height", "default-height"),
                ("window-maximized", "maximized"),
            ] {
                self.settings.bind(key, &*window, property).build();
            }
            self.status_page.set_icon_name(Some(APP_ID));
            self.film_page.set_menu(self.main_menu.upcast_ref());
            window.accept_drops();
            window.action_set_enabled("win.export", false);
            self.export_page.connect_ended(glib::clone!(
                #[weak]
                window,
                move || {
                    if window.imp().leaving.get() {
                        window.quit();
                    }
                }
            ));
            window.show_recent();
        }
    }

    impl WidgetImpl for GpxfilmWindow {}
    impl WindowImpl for GpxfilmWindow {
        fn close_request(&self) -> glib::Propagation {
            if self.export_page.is_working() {
                self.obj().ask_to_stop();
                return glib::Propagation::Stop;
            }
            self.parent_close_request()
        }
    }
    impl ApplicationWindowImpl for GpxfilmWindow {}
    impl AdwApplicationWindowImpl for GpxfilmWindow {}
}

glib::wrapper! {
    pub(crate) struct GpxfilmWindow(ObjectSubclass<imp::GpxfilmWindow>)
        @extends adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
            gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

#[gtk::template_callbacks]
impl GpxfilmWindow {
    pub(crate) fn new(app: &adw::Application) -> Self {
        glib::Object::builder().property("application", app).build()
    }

    pub(crate) fn open(&self, gpx: PathBuf) {
        let imp = self.imp();
        // A file opened from outside does not end the export.
        if imp.export_page.is_working() {
            return;
        }
        imp.film_page.open(gpx);
        imp.pages.set_visible_child_name("film");
    }

    #[cfg(debug_assertions)]
    pub(crate) fn film_page(&self) -> crate::film_page::FilmPage {
        self.imp().film_page.get()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn export_page(&self) -> crate::export_page::ExportPage {
        self.imp().export_page.get()
    }

    // Whether something new can be started: the keys work also with a dialog
    // open and while a film is exported.
    fn is_free(&self) -> bool {
        self.visible_dialog().is_none() && !self.imp().export_page.is_working()
    }

    fn show_export(&self) {
        if !self.is_free() {
            return;
        }
        let Some((film, scene, length)) = self.imp().film_page.exported() else {
            return;
        };
        let window = self.downgrade();
        let dialog = ExportDialog::new(length, move |export| {
            if let Some(window) = window.upgrade() {
                let imp = window.imp();
                imp.export_page
                    .start(film.clone(), export, Arc::clone(&scene));
                imp.pages.set_visible_child_name("export");
            }
        });
        dialog.present(Some(self));
    }

    /// Ends the app, after a question when a film is being made. A dialog
    /// that is open does not hold it.
    pub(crate) fn leave(&self) {
        if self.imp().export_page.is_working() {
            self.ask_to_stop();
        } else {
            self.quit();
        }
    }

    fn quit(&self) {
        if let Some(app) = self.application() {
            app.quit();
        }
    }

    fn ask_to_stop(&self) {
        let imp = self.imp();
        if imp.asking.replace(true) {
            return;
        }
        let dialog = adw::AlertDialog::new(
            Some(&gettext("Stop the Export?")),
            Some(&gettext(
                "The film is not finished. Closing the app stops the export.",
            )),
        );
        dialog.add_response("go-on", &gettext("_Keep Exporting"));
        dialog.add_response("stop", &gettext("_Stop and Close"));
        dialog.set_response_appearance("stop", adw::ResponseAppearance::Destructive);
        dialog.set_close_response("go-on");
        dialog.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, response| {
                    window.imp().asking.set(false);
                    if response == "stop" {
                        window.imp().leaving.set(true);
                        // It may have ended while the question was open.
                        if window.imp().export_page.is_working() {
                            window.imp().export_page.stop();
                        } else {
                            window.quit();
                        }
                    }
                }
            ),
        );
        dialog.present(Some(self));
    }

    async fn choose_gpx(&self) {
        if !self.is_free() {
            return;
        }
        let title = gettext("Open a GPX File");
        let kinds = (gettext("GPX Files"), choose::GPX);
        if let Some(gpx) = choose::file(self, &title, Some(kinds)).await {
            self.open(gpx);
        }
    }

    fn accept_drops(&self) {
        let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        target.connect_drop(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            false,
            move |_, dropped, _, _| {
                let files = dropped.get::<gdk::FileList>().map(|list| list.files());
                let path = files.ok().and_then(|files| files.first()?.path());
                if let Some(gpx) = path.clone() {
                    window.open(gpx);
                }
                path.is_some()
            }
        ));
        self.add_controller(target);
    }

    fn show_recent(&self) {
        let imp = self.imp();
        let recent = Recent::all();
        imp.recent_group.set_visible(!recent.is_empty());
        imp.recent_list.remove_all();
        for file in recent {
            let row = adw::ActionRow::builder()
                .name("recent_row")
                .title(glib::markup_escape_text(&file.title))
                .subtitle(glib::markup_escape_text(&file.about()))
                .activatable(true)
                .build();
            row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            imp.recent_list.append(&row);
        }
    }

    #[template_callback]
    fn on_recent(&self, row: &gtk::ListBoxRow) {
        if let Some(file) = Recent::all().into_iter().nth(row.index() as usize) {
            self.open(file.gpx);
        }
    }
}
