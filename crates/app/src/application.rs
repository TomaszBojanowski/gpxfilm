// SPDX-License-Identifier: GPL-3.0-or-later

use adw::prelude::*;
use gettextrs::gettext;
use gtk::{gio, glib};

use crate::config::{APP_ID, BASE_ID, GETTEXT_PACKAGE, RESOURCE_BASE_PATH, VERSION, app_name};
use crate::window::GpxfilmWindow;

pub(crate) fn run() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id(APP_ID)
        // The development profile has its own ID, but the resources of the
        // default one; libadwaita loads `shortcuts-dialog.ui` from here.
        .resource_base_path(RESOURCE_BASE_PATH)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.connect_startup(add_actions);
    app.connect_activate(|app| {
        show_window(app);
    });
    app.connect_open(|app, files, _| {
        let gpx = files.first().and_then(FileExt::path);
        if let (Some(window), Some(gpx)) = (show_window(app), gpx) {
            window.open(gpx);
        }
    });
    app.run()
}

// The window of the app, made when there is none; none without its
// settings.
fn show_window(app: &adw::Application) -> Option<GpxfilmWindow> {
    if let Some(window) = app.active_window().and_downcast::<GpxfilmWindow>() {
        window.present();
        return Some(window);
    }
    // GIO ends a program that asks for a schema that is not there.
    let schemas = gio::SettingsSchemaSource::default();
    if schemas
        .and_then(|found| found.lookup(BASE_ID, true))
        .is_none()
    {
        glib::g_critical!(
            GETTEXT_PACKAGE,
            "no settings schema {BASE_ID}: install the app, or run it from the \
             build folder with `meson devenv -C build ./crates/gpxfilm`"
        );
        app.quit();
        return None;
    }
    let window = GpxfilmWindow::new(app);
    window.present();
    #[cfg(debug_assertions)]
    {
        crate::smoothness::check_if_asked(app, &window);
        crate::tour::start_if_asked(app, &window);
    }
    Some(window)
}

fn add_actions(app: &adw::Application) {
    let quit = gio::ActionEntry::builder("quit")
        .activate(|app: &adw::Application, _, _| {
            match app.active_window().and_downcast::<GpxfilmWindow>() {
                Some(window) => window.leave(),
                None => app.quit(),
            }
        })
        .build();
    let about = gio::ActionEntry::builder("about")
        .activate(|app: &adw::Application, _, _| show_about(app))
        .build();
    app.add_action_entries([quit, about]);
    app.set_accels_for_action("app.quit", &["<Control>q"]);
    app.set_accels_for_action("win.open", &["<Control>o"]);
    app.set_accels_for_action("win.preferences", &["<Control>comma"]);
    app.set_accels_for_action("win.export", &["<Control>e"]);
    app.set_accels_for_action("win.toggle-options", &["F9"]);
    app.set_accels_for_action("window.close", &["<Control>w"]);
}

fn show_about(app: &adw::Application) {
    let dialog = adw::AboutDialog::builder()
        .application_name(app_name())
        .application_icon(APP_ID)
        .developer_name("Tomasz Bojanowski")
        .version(VERSION)
        .comments(gettext("Make films of GPX tracks"))
        .copyright("© 2026 Tomasz Bojanowski")
        .license_type(gtk::License::Gpl30)
        // Translators: your name and email, one translator per line.
        .translator_credits(gettext("translator-credits"))
        .build();
    let aerial = format!(
        "{} https://github.com/TomaszBojanowski/gpxfilm/blob/main/THIRD-PARTY-LICENSES.md",
        gettext("Aerial photographs: the institution named on the film")
    );
    dialog.add_acknowledgement_section(
        Some(&gettext("Maps and Data")),
        &[
            "OpenStreetMap (ODbL) https://www.openstreetmap.org/copyright",
            "Mapterhorn https://mapterhorn.com/attribution/",
            "OpenTopoMap (CC BY-SA) https://opentopomap.org/about",
            "EOxCloudless 2016, EOX (CC BY 4.0) https://cloudless.eox.at/",
            "Natural Earth https://www.naturalearthdata.com/",
            &aerial,
        ],
    );
    for (typeface, copyright) in [
        (
            "Big Shoulders Display",
            "© 2019 The Big Shoulders Project Authors",
        ),
        ("Figtree", "© 2022 The Figtree Project Authors"),
    ] {
        dialog.add_legal_section(
            typeface,
            Some(copyright),
            gtk::License::Custom,
            Some("<a href=\"https://openfontlicense.org/\">SIL Open Font License 1.1</a>"),
        );
    }
    dialog.present(app.active_window().as_ref());
}
