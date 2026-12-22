// SPDX-License-Identifier: GPL-3.0-or-later

//! The window: a film of a GPX track, made without the terminal.

mod application;
mod choose;
mod config;
mod export_dialog;
mod export_page;
mod film_job;
mod film_page;
mod new_film;
mod notice_text;
mod options_panel;
mod preferences;
mod recent;
mod sentences;
#[cfg(debug_assertions)]
mod smoothness;
#[cfg(debug_assertions)]
mod tour;
mod window;
mod work_area;

use gettextrs::{bind_textdomain_codeset, bindtextdomain, textdomain};
use gtk::{gio, glib};

fn main() -> glib::ExitCode {
    // GTK sets the locale of the system when it starts, before the first
    // text is translated. Without its translations the window is in
    // English, so a failure here is only worth a note.
    let translations = bindtextdomain(config::GETTEXT_PACKAGE, config::localedir())
        .and_then(|_| bind_textdomain_codeset(config::GETTEXT_PACKAGE, "UTF-8"))
        .and_then(|_| textdomain(config::GETTEXT_PACKAGE));
    if let Err(error) = translations {
        glib::g_warning!(config::GETTEXT_PACKAGE, "no translations: {error}");
    }
    gio::resources_register_include!("gpxfilm.gresource")
        .expect("the resources are built into the program");
    gpxfilm_engine::leave_a_core();
    glib::set_application_name(config::app_name());
    application::run()
}
