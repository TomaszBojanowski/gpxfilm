// SPDX-License-Identifier: GPL-3.0-or-later

use jiff::civil::{Date, Time};

const DASHES: [char; 3] = ['-', '–', '—'];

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

// The title of a film: the name of its track without the dates at its ends
// and the kind of activity, or the name of its file.
pub(super) fn title<'a>(name: Option<&'a str>, file: &'a str) -> &'a str {
    let name = name.map(without_dates).filter(|name| !name.is_empty());
    without_activity(name.unwrap_or(file))
}

fn without_dates(name: &str) -> &str {
    let mut rest = name;
    loop {
        rest = if let Some(after) = after_date(rest) {
            after.trim_start_matches(is_joint)
        } else if let Some(before) = before_date(rest) {
            before.trim_end_matches(is_joint)
        } else {
            return rest;
        }
    }
}

fn is_joint(letter: char) -> bool {
    letter.is_whitespace() || letter == '_' || letter == ',' || DASHES.contains(&letter)
}

// What follows the date a text starts with, and the time after it.
fn after_date(text: &str) -> Option<&str> {
    let ([first, month, last], rest) = numbers(text, &['-', '.', '/'])?;
    let (year, day) = match (first.len(), last.len()) {
        (4, 1..=2) => (first, last),
        (1..=2, 4) => (last, first),
        _ => return None,
    };
    let (year, month, day) = (year.parse().ok()?, month.parse().ok()?, day.parse().ok()?);
    // The month comes first in American dates.
    Date::new(year, month, day)
        .or_else(|_| Date::new(year, day, month))
        .ok()?;
    [after_time(rest), Some(rest)]
        .into_iter()
        .flatten()
        .find(|rest| rest.is_empty() || rest.starts_with(is_joint) && !is_range(rest))
}

fn after_time(text: &str) -> Option<&str> {
    let text = text.trim_start_matches(is_joint);
    let (hour, minute, second, rest) = match numbers(text, &[':', '.']) {
        Some(([hour, minute, second], rest)) => (hour, minute, second, rest),
        None => {
            let (hour, rest) = number(text)?;
            let (minute, rest) = number(rest.strip_prefix([':', '.'])?)?;
            (hour, minute, "00", rest)
        }
    };
    if hour.len() > 2 || minute.len() != 2 || second.len() != 2 {
        return None;
    }
    let (hour, minute, second) = (hour.parse(), minute.parse(), second.parse());
    Time::new(hour.ok()?, minute.ok()?, second.ok()?, 0).ok()?;
    Some(rest)
}

// What comes before the date, and the time after it, a text ends with.
fn before_date(text: &str) -> Option<&str> {
    text.char_indices()
        .map(|(at, _)| text.split_at(at))
        .find(|(before, date)| {
            let is_range = before
                .strip_suffix(DASHES)
                .is_some_and(|before| before.ends_with(|letter: char| letter.is_ascii_digit()));
            before.ends_with(is_joint) && !is_range && after_date(date) == Some("")
        })
        .map(|(before, _)| before)
}

// Whether a range of dates ("14-16.06.2025") goes on: its days are no date
// of their own.
fn is_range(rest: &str) -> bool {
    rest.strip_prefix(DASHES)
        .is_some_and(|rest| rest.starts_with(|letter: char| letter.is_ascii_digit()))
}

// The three numbers a text starts with, the same separator between them.
fn numbers<'a>(text: &'a str, separators: &[char]) -> Option<([&'a str; 3], &'a str)> {
    let (first, rest) = number(text)?;
    let separator = rest.chars().next().filter(|it| separators.contains(it))?;
    let (second, rest) = number(rest.strip_prefix(separator)?)?;
    let (third, rest) = number(rest.strip_prefix(separator)?)?;
    Some(([first, second, third], rest))
}

fn number(text: &str) -> Option<(&str, &str)> {
    let end = text
        .find(|letter: char| !letter.is_ascii_digit())
        .unwrap_or(text.len());
    (end > 0).then(|| text.split_at(end))
}

// The name of a track without the kind of activity at its end.
fn without_activity(name: &str) -> &str {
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
    use super::{title, without_activity};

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

    #[test]
    fn a_date_at_an_end_of_the_name_is_no_part_of_the_title() {
        for (name, expected) in [
            ("2025-06-14 8.30 Lake Loop", "Lake Loop"),
            ("2025-06-14 8:30 Lake Loop", "Lake Loop"),
            ("2025-06-14 8:30:07 - Lake Loop", "Lake Loop"),
            ("2025-06-14_9.05_Lake Loop", "Lake Loop"),
            ("14.06.2025 – Lake Loop", "Lake Loop"),
            ("Lake Loop, 4.6.2025", "Lake Loop"),
            ("Lake Loop - 14/06/2025 8:30", "Lake Loop"),
            ("Lake Loop 06/14/2025", "Lake Loop"),
            ("14.06.2025 Lake Loop 2025-06-14 8:30", "Lake Loop"),
            ("2025-06-14 25 Lakes", "25 Lakes"),
            ("2025-06-14 Lake Loop Hiking", "Lake Loop"),
            ("2025-06-14 Hiking", "Hiking"),
        ] {
            assert_eq!(title(Some(name), "file"), expected, "{name}");
        }
    }

    #[test]
    fn numbers_that_are_no_date_stay_in_the_title() {
        for name in [
            "Tour 2026",
            "2026 Tour",
            "Szlak 24",
            "Loop 8.30",
            "8:30 Loop",
            "Loop 2025-13-14",
            "Loop 1.2.3",
            "Before 14.06.2025 and after",
            "14-16.06.2025 Loop",
            "Loop 14–16.06.2025",
            "2025-06-14-16 Loop",
            "Loop2025-06-14",
        ] {
            assert_eq!(title(Some(name), "file"), name);
        }
    }

    #[test]
    fn a_name_that_is_only_a_date_gives_way_to_the_name_of_the_file() {
        assert_eq!(title(Some("2025-06-14 8.30"), "lake"), "lake");
        assert_eq!(title(Some("14.06.2025"), "2025-06-14"), "2025-06-14");
        assert_eq!(title(None, "lake"), "lake");
    }
}
