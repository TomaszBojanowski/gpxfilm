// SPDX-License-Identifier: GPL-3.0-or-later

//! What Meson decides when the program is built; plain `cargo build` falls
//! back to defaults.

/// The settings schema, the same in both build profiles: a development
/// build uses the settings of the default one.
pub(crate) const BASE_ID: &str = "me.bojanowski.Gpxfilm";
/// `BASE_ID`, or the same with `.Devel` in the development profile
/// (`meson setup -Dprofile=development`).
pub(crate) const APP_ID: &str = match option_env!("GPXFILM_APP_ID") {
    Some(id) => id,
    None => BASE_ID,
};
/// Where the interface files and the icon are in the resources, the same in
/// both profiles.
pub(crate) const RESOURCE_BASE_PATH: &str = "/me/bojanowski/Gpxfilm";
pub(crate) const GETTEXT_PACKAGE: &str = "gpxfilm";
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
const INSTALLED_LOCALEDIR: &str = match option_env!("GPXFILM_LOCALEDIR") {
    Some(folder) => folder,
    None => "/usr/local/share/locale",
};

/// Where the downloaded maps and data are kept, the same as for the
/// command.
pub(crate) fn cache_folder() -> std::path::PathBuf {
    gtk::glib::user_cache_dir().join("gpxfilm")
}

/// Built with `-Dprofile=development`.
pub(crate) fn is_development() -> bool {
    APP_ID != BASE_ID
}

/// What a person calls the app.
pub(crate) fn app_name() -> &'static str {
    if is_development() {
        "gpxfilm (Devel)"
    } else {
        "gpxfilm"
    }
}

/// The folder with the translations. Debug builds run under `meson devenv`
/// read those of the build folder, which `GPXFILM_LOCALEDIR` names there.
pub(crate) fn localedir() -> String {
    #[cfg(debug_assertions)]
    if let Ok(folder) = std::env::var("GPXFILM_LOCALEDIR") {
        return folder;
    }
    INSTALLED_LOCALEDIR.to_owned()
}
