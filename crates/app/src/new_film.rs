// SPDX-License-Identifier: GPL-3.0-or-later

//! What a new film starts with, as the settings of the app keep it.

use std::path::{Path, PathBuf};

use gettextrs::pgettext;
use gpxfilm_engine::{FrameSize, Language, MapKind, Network, Settings};
use gtk::gio;
use gtk::prelude::*;

use crate::config::BASE_ID;
use crate::options_panel::{LABEL_STYLES, place_in};

/// The names the settings have for the choices, in the order of the rows.
pub(crate) const LANGUAGES: [&str; 3] = ["app", "en", "pl"];
pub(crate) const STYLES: [&str; 3] = ["strong", "plain", "badges"];
pub(crate) const MAPS: [&str; 5] = ["terrain", "topo", "satellite", "aerial", "own"];

pub(crate) fn settings(size: FrameSize, fps: u32) -> Settings {
    let kept = gio::Settings::new(BASE_ID);
    let path = |key: &str| {
        let path = kept.string(key);
        (!path.is_empty()).then(|| PathBuf::from(path.as_str()))
    };
    let style = kept.string("label-style");
    let usual = Settings::default();
    Settings {
        size,
        fps,
        language: language(&kept.string("film-language")),
        label_style: LABEL_STYLES[place_in(&STYLES, &style.as_str()) as usize],
        map: map(&kept.string("map"), &own_map()),
        color: color(&kept.string("route-color")).unwrap_or(usual.color),
        font: path("title-font"),
        logo: path("logo"),
        ..usual
    }
}

/// The services films are made with, those of the user first of all.
pub(crate) fn network(cache: PathBuf) -> Network {
    let kept = gio::Settings::new(BASE_ID);
    let mut network = Network::new(cache);
    let overpass = kept.string("overpass-address");
    if !overpass.is_empty() {
        network.overpass = vec![overpass.into()];
    }
    let nominatim = kept.string("nominatim-address");
    if !nominatim.is_empty() {
        network.nominatim = nominatim.into();
    }
    network
}

/// The address of tiles of the user, or an empty one.
pub(crate) fn own_map() -> String {
    gio::Settings::new(BASE_ID).string("tile-address").into()
}

fn language(name: &str) -> Language {
    // Translators: the code of the language of this translation, "pl" for
    // Polish. The texts on a film are in English or in Polish.
    let own = pgettext("code of the language", "en");
    match (name, own.as_str()) {
        ("pl", _) | ("app", "pl") => Language::Polish,
        _ => Language::English,
    }
}

fn map(name: &str, own_map: &str) -> MapKind {
    match name {
        "topo" => MapKind::Topo,
        "satellite" => MapKind::Satellite,
        "aerial" => MapKind::Aerial,
        "own" if !own_map.is_empty() => MapKind::Tiles(own_map.to_owned()),
        _ => MapKind::Terrain,
    }
}

// "#E5202E"
fn color(text: &str) -> Option<[u8; 3]> {
    let value = u32::from_str_radix(text.strip_prefix('#')?, 16).ok()?;
    let [_, red, green, blue] = value.to_be_bytes();
    Some([red, green, blue])
}

pub(crate) fn color_text([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02X}{green:02X}{blue:02X}")
}

/// Keeps a file for new films, or none.
pub(crate) fn keep_path(key: &str, path: Option<&Path>) {
    // A name that is no text cannot be kept in the settings.
    keep(key, path.and_then(Path::to_str).unwrap_or(""));
}

pub(crate) fn keep(key: &str, value: &str) {
    if let Err(error) = gio::Settings::new(BASE_ID).set_string(key, value) {
        gtk::glib::g_warning!("gpxfilm", "cannot keep {key}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use gpxfilm_engine::MapKind;

    use super::{color, color_text, map};

    #[test]
    fn a_color_is_kept_as_people_write_it() {
        assert_eq!(color("#E5202E"), Some([0xE5, 0x20, 0x2E]));
        assert_eq!(color_text([0xE5, 0x20, 0x2E]), "#E5202E");
        assert_eq!(color("red"), None);
    }

    #[test]
    fn an_own_map_without_an_address_is_the_terrain() {
        assert_eq!(map("own", ""), MapKind::Terrain);
        assert_eq!(map("own", "x/{z}"), MapKind::Tiles("x/{z}".into()));
    }
}
