// SPDX-License-Identifier: GPL-3.0-or-later

// The file of the user's own labels, one a line: a place ("46.6187,
// 12.3085 Name"), a distance along the route ("3.2 km Name") or a time of
// day ("12:39 Name"). Empty lines and those that start with # are skipped.

use std::fs;
use std::path::Path;

use crate::clock::Clock;
use crate::numbers::interpolate;
use crate::projection::MapPoint;
use crate::{Error, Job, Notice, Track};

pub(crate) fn read(
    path: &Path,
    track: &Track,
    clock: &Clock,
    job: &Job,
) -> Result<Vec<(String, MapPoint)>, Error> {
    let text = fs::read_to_string(path).map_err(|source| Error::ReadFile {
        path: path.to_owned(),
        source,
    })?;
    let lines = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let mut labels = Vec::new();
    for line in lines {
        let place = position(line)
            .map(|((latitude, longitude), name)| {
                (name, track.projection.point(latitude, longitude))
            })
            .or_else(|| along(line, track).or_else(|| at_time(line, track, clock)));
        match place {
            Some((name, point)) => labels.push((name.to_owned(), point)),
            None => job.notice(Notice::UnreadableLabel { line: line.into() }),
        }
    }
    Ok(labels)
}

// A number at the start of a text, with a point or a comma, whether it has
// a fraction, and the text after it.
fn number(text: &str) -> Option<(f64, bool, &str)> {
    let digits = |from: usize| {
        text[from..]
            .find(|letter: char| !letter.is_ascii_digit())
            .map_or(text.len(), |length| from + length)
    };
    let whole = digits(usize::from(text.starts_with('-')));
    let has_fraction = text[whole..].starts_with(['.', ',']) && digits(whole + 1) > whole + 1;
    let end = if has_fraction {
        digits(whole + 1)
    } else {
        whole
    };
    let value = text[..end].replace(',', ".").parse().ok()?;
    Some((value, has_fraction, &text[end..]))
}

// The name at the end of a line, after at least one space.
fn name(rest: &str) -> Option<&str> {
    let name = rest.trim_start();
    (name.len() < rest.len() && !name.is_empty()).then_some(name)
}

fn position(line: &str) -> Option<((f64, f64), &str)> {
    let (latitude, first_is_decimal, rest) = number(line)?;
    let second = rest.trim_start_matches([' ', ',', ';']);
    let (longitude, second_is_decimal, rest) = number(second)?;
    (first_is_decimal && second_is_decimal).then_some(((latitude, longitude), name(rest)?))
}

fn along<'a>(line: &'a str, track: &Track) -> Option<(&'a str, MapPoint)> {
    let (km, _, rest) = number(line)?;
    let (unit, rest) = rest.trim_start().split_at_checked(2)?;
    if !unit.eq_ignore_ascii_case("km") {
        return None;
    }
    // Kilometres as the film shows them.
    let along_m = interpolate(km * 1000.0, &track.shown_m, &track.along_m);
    Some((name(rest)?, track.nearest_vertex(along_m)))
}

fn at_time<'a>(line: &'a str, track: &Track, clock: &Clock) -> Option<(&'a str, MapPoint)> {
    let times = track.times.as_ref()?;
    let (hour, rest) = line.split_once(':')?;
    let (minute, rest) = rest.split_at_checked(2)?;
    let at_s = clock.seconds_at(times.start_s, hour.parse().ok()?, minute.parse().ok()?)?;
    let along_m = times.place(at_s, &track.along_m);
    Some((name(rest)?, track.nearest_vertex(along_m)))
}

#[cfg(test)]
mod tests {
    use super::{name, number, position};

    #[test]
    fn a_label_starts_with_numbers_written_either_way() {
        let here = Some(((46.6187, -12.3085), "Rifugio Auronzo"));
        for line in [
            "46.6187, -12.3085 Rifugio Auronzo",
            "46,6187 -12,3085   Rifugio Auronzo",
            "46.6187;-12.3085 Rifugio Auronzo",
        ] {
            assert_eq!(position(line), here, "{line}");
        }
        for line in [
            "46.6187, -12.3085",
            "46 12 Rifugio",
            "3.2 km Rifugio",
            "Rifugio",
        ] {
            assert_eq!(position(line), None, "{line}");
        }
        assert_eq!(number("3,2 km Dom"), Some((3.2, true, " km Dom")));
        assert_eq!(number("3 km Dom"), Some((3.0, false, " km Dom")));
        assert_eq!(name("Dom"), None);
    }
}
