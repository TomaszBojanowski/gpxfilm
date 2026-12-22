// SPDX-License-Identifier: GPL-3.0-or-later

// The texts of the film in its language.

use crate::Language;

pub(crate) struct Texts {
    pub(crate) distance: &'static str,
    pub(crate) ascent: &'static str,
    pub(crate) elapsed: &'static str,
    pub(crate) time: &'static str,
    pub(crate) elevation: &'static str,
    pub(crate) speed: &'static str,
    pub(crate) heart_rate: &'static str,
    pub(crate) slope: &'static str,
    pub(crate) stop: &'static str,
    pub(crate) moving: &'static str,
    pub(crate) highest_point: &'static str,
    // The map and the end of the route, in the names of pictures.
    pub(crate) map: &'static str,
    pub(crate) end: &'static str,
    pub(crate) start: &'static str,
    pub(crate) finish: &'static str,
    pub(crate) start_and_finish: &'static str,
    // As they stand after the day of a date.
    pub(crate) months: [&'static str; 12],
    decimal: char,
    // Credits and parts of them, each with its translation.
    credits: &'static [(&'static str, &'static str)],
}

// Between a number and its unit: the two are never on different lines.
const NO_BREAK: char = '\u{a0}';
const MINUS: &str = "\u{2212}";

const ENGLISH: Texts = Texts {
    distance: "distance",
    ascent: "ascent",
    elapsed: "elapsed",
    time: "time",
    elevation: "elevation",
    speed: "speed",
    heart_rate: "heart rate",
    slope: "slope",
    stop: "stop",
    moving: "moving",
    highest_point: "highest point",
    map: "map",
    end: "finish",
    start: "Start",
    finish: "Finish",
    start_and_finish: "Start and finish",
    months: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    decimal: '.',
    credits: &[],
};

const POLISH: Texts = Texts {
    distance: "dystans",
    ascent: "suma podejść",
    elapsed: "na trasie",
    time: "godzina",
    elevation: "wysokość",
    speed: "prędkość",
    heart_rate: "tętno",
    slope: "nachylenie",
    stop: "postój",
    moving: "w ruchu",
    highest_point: "najwyższy punkt",
    map: "mapa",
    end: "meta",
    start: "Start",
    finish: "Meta",
    start_and_finish: "Start i meta",
    months: [
        "stycznia",
        "lutego",
        "marca",
        "kwietnia",
        "maja",
        "czerwca",
        "lipca",
        "sierpnia",
        "września",
        "października",
        "listopada",
        "grudnia",
    ],
    decimal: ',',
    credits: &[
        (
            "modified Copernicus Sentinel data",
            "zmodyfikowane dane Copernicus Sentinel",
        ),
        ("Imagery: ", "Zdjęcia: "),
        (", edited", ", przerobione"),
        ("Map: user-supplied background", "Mapa: podkład użytkownika"),
        ("Map: ", "Mapa: "),
        ("Names: ", "Nazwy: "),
        ("Orthophotomap: ", "Ortofotomapa: "),
        ("Terrain: ", "Teren: "),
        ("Trails: ", "Szlaki: "),
        ("style © OpenTopoMap", "styl © OpenTopoMap"),
    ],
};

impl Texts {
    pub(crate) fn of(language: Language) -> &'static Self {
        match language {
            Language::English => &ENGLISH,
            Language::Polish => &POLISH,
        }
    }

    pub(crate) fn credit(&self, credit: &str) -> String {
        self.credits
            .iter()
            .fold(credit.to_owned(), |credit, (english, own)| {
                credit.replace(english, own)
            })
    }

    pub(crate) fn number(&self, value: f64, digits: usize) -> String {
        format!("{value:.digits$}")
            .replace('.', &self.decimal.to_string())
            .replace('-', MINUS)
    }

    // "7.5 km": a tenth of a kilometre, halves up.
    pub(crate) fn kilometres(&self, metres: f64) -> String {
        let tenths = (metres / 100.0).round() / 10.0;
        self.with_unit(tenths, 1, "km")
    }

    pub(crate) fn metres(&self, metres: f64) -> String {
        self.with_unit(metres.round_ties_even(), 0, "m")
    }

    pub(crate) fn with_unit(&self, value: f64, digits: usize, unit: &str) -> String {
        format!("{}{NO_BREAK}{unit}", self.number(value, digits))
    }
}

// "2 h 24 min"
pub(crate) fn duration(seconds: f64) -> String {
    let minutes = (seconds / 60.0).round_ties_even() as u64;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    format!("{hours}{NO_BREAK}h{NO_BREAK}{minutes:02}{NO_BREAK}min")
}
