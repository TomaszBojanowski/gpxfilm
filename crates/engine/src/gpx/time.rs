// SPDX-License-Identifier: GPL-3.0-or-later

const SECONDS_PER_DAY: f64 = 86_400.0;
const MINUTES_PER_DAY: i64 = 1440;
// Years outside this range are placeholders such as 0001-01-01 or
// 9999-12-31, not times of a recording.
const YEARS: std::ops::RangeInclusive<i64> = 1900..=2200;

// The time of a point in seconds since 1970-01-01 UTC, from an ISO 8601
// time as exporters write it: Z or z, any number of fraction digits (also
// after a comma), an offset with or without a colon or with hours only, a
// space instead of T, no seconds. A time without a zone is taken as UTC.
// None when the text is not such a time.
pub(crate) fn unix_seconds(text: &str) -> Option<f64> {
    let mut rest = text.trim();
    let year = digits(&mut rest, 4)?;
    literal(&mut rest, &['-'])?;
    let month = digits(&mut rest, 2)?;
    literal(&mut rest, &['-'])?;
    let day = digits(&mut rest, 2)?;
    literal(&mut rest, &['T', 't', ' '])?;
    let hour = digits(&mut rest, 2)?;
    literal(&mut rest, &[':'])?;
    let minute = digits(&mut rest, 2)?;
    let mut second = 0.0;
    if literal(&mut rest, &[':']).is_some() {
        second = digits(&mut rest, 2)? as f64;
        if literal(&mut rest, &['.', ',']).is_some() {
            let fraction = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if fraction == 0 {
                return None;
            }
            second += format!("0.{}", &rest[..fraction]).parse::<f64>().ok()?;
            rest = &rest[fraction..];
        }
    }
    rest = rest.trim_start();
    let mut offset_minutes = 0;
    if let Some(sign) = literal(&mut rest, &['+', '-']) {
        offset_minutes = 60 * digits(&mut rest, 2)?;
        // The minutes are optional, and so is the colon before them.
        if literal(&mut rest, &[':']).is_some() || !rest.is_empty() {
            offset_minutes += digits(&mut rest, 2)?;
        }
        if offset_minutes >= MINUTES_PER_DAY {
            return None;
        }
        if sign == '-' {
            offset_minutes = -offset_minutes;
        }
    } else {
        // Z is optional.
        let _ = literal(&mut rest, &['Z', 'z']);
    }
    let on_the_calendar = (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60.0;
    if !rest.is_empty() || !YEARS.contains(&year) || !on_the_calendar {
        return None;
    }
    let minutes = (hour * 60 + minute - offset_minutes) as f64;
    Some(days_since_1970(year, month, day) as f64 * SECONDS_PER_DAY + minutes * 60.0 + second)
}

// The year a time falls in, in UTC.
pub(crate) fn year(unix_seconds: f64) -> i64 {
    // The civil-from-days algorithm of Howard Hinnant, the year alone.
    let days = (unix_seconds / SECONDS_PER_DAY).floor() as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    // The year of the algorithm starts in March.
    era * 400 + year_of_era + i64::from(day_of_year >= 306)
}

// Takes exactly `count` digits off the front of `rest`.
fn digits(rest: &mut &str, count: usize) -> Option<i64> {
    let number = rest
        .get(..count)
        .filter(|number| number.bytes().all(|byte| byte.is_ascii_digit()))?;
    *rest = &rest[count..];
    number.parse().ok()
}

// Takes one of `allowed` off the front of `rest`.
fn literal(rest: &mut &str, allowed: &[char]) -> Option<char> {
    let first = rest
        .chars()
        .next()
        .filter(|first| allowed.contains(first))?;
    *rest = &rest[first.len_utf8()..];
    Some(first)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

// The days-from-civil algorithm of Howard Hinnant.
fn days_since_1970(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}
