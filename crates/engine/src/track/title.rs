// SPDX-License-Identifier: GPL-3.0-or-later

// What Garmin adds to the name of a track.
const ACTIVITIES: [&str; 16] = [
    "Mountain Biking",
    "Trail Running",
    "Cycling",
    "Running",
    "Walking",
    "Hiking",
    "Piesze wędrówki",
    "Wędrówka",
    "Chód",
    "Spacer",
    "Bieg terenowy",
    "Bieganie",
    "Bieg",
    "Kolarstwo górskie",
    "Kolarstwo",
    "Jazda rowerem",
];

// The name of a track without the kind of activity at its end.
pub(super) fn without_activity(name: &str) -> &str {
    let lower = name.to_lowercase();
    ACTIVITIES
        .iter()
        .find_map(|activity| {
            let start = lower.strip_suffix(&activity.to_lowercase())?;
            // Both cases of these letters take the same number of bytes.
            let start = name.get(..start.len())?;
            start
                .ends_with(char::is_whitespace)
                .then(|| start.trim_end())
        })
        .filter(|name| !name.is_empty())
        .unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::without_activity;

    #[test]
    fn the_kind_of_activity_is_no_part_of_the_title() {
        for (name, title) in [
            (
                "Tre Cime di Lavaredo Piesze wędrówki",
                "Tre Cime di Lavaredo",
            ),
            ("Zakopane BIEG TERENOWY", "Zakopane"),
            ("Morning Trail Running", "Morning"),
            ("Hiking", "Hiking"),
            ("Viking", "Viking"),
        ] {
            assert_eq!(without_activity(name), title);
        }
    }
}
