// SPDX-License-Identifier: GPL-3.0-or-later

use jiff::civil::DateTime;
use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};

use crate::Error;

// The time of day and the date in the time zone of the film.
pub(crate) struct Clock {
    zone: TimeZone,
}

// The date and the time a camera stored.
pub(crate) struct LocalTime {
    pub(crate) year: i16,
    pub(crate) month: i16,
    pub(crate) day: i16,
    pub(crate) hour: i16,
    pub(crate) minute: i16,
    pub(crate) second: i16,
}

impl Clock {
    // In the zone with this name ("Europe/Rome"), or in that of the system.
    pub(crate) fn new(zone: Option<&str>) -> Result<Self, Error> {
        let zone = match zone {
            None => TimeZone::system(),
            Some(name) => TimeZone::get(name).map_err(|_| Error::TimeZone { name: name.into() })?,
        };
        Ok(Self { zone })
    }

    fn at(&self, unix_s: f64) -> ZonedDateTime {
        Timestamp::from_second(unix_s.floor() as i64)
            .unwrap_or_default()
            .to_zoned_datetime(self.zone.clone())
    }

    // "09:12"
    pub(crate) fn time(&self, unix_s: f64) -> String {
        let at = self.at(unix_s);
        format!("{:02}:{:02}", at.hour(), at.minute())
    }

    // The day, the month (1 to 12) and the year.
    pub(crate) fn date(&self, unix_s: f64) -> (i8, i8, i16) {
        let at = self.at(unix_s);
        (at.day(), at.month(), at.year())
    }

    // The moment of a local time in seconds since 1970, with the offset of
    // its zone from UTC or else in the zone of the film. None for no time.
    pub(crate) fn unix_s(&self, time: &LocalTime, offset_s: Option<i32>) -> Option<f64> {
        let small = |number: i16| i8::try_from(number).ok();
        let local = DateTime::new(
            time.year,
            small(time.month)?,
            small(time.day)?,
            small(time.hour)?,
            small(time.minute)?,
            small(time.second)?,
            0,
        )
        .ok()?;
        let zone = match offset_s {
            Some(offset_s) => TimeZone::fixed(Offset::from_seconds(offset_s).ok()?),
            None => self.zone.clone(),
        };
        let moment = zone.to_timestamp(local).ok()?;
        Some(moment.as_second() as f64)
    }

    // How long after `start_s` the given time of the same day is, in
    // seconds; before it, a negative number. None for no time of day.
    pub(crate) fn seconds_at(&self, start_s: f64, hour: i8, minute: i8) -> Option<f64> {
        let day = self.at(start_s).with().hour(hour).minute(minute);
        let at = day.second(0).subsec_nanosecond(0).build().ok()?;
        Some(at.timestamp().as_second() as f64 - start_s)
    }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "a panic is how a test fails")]
mod tests {
    use super::Clock;

    #[test]
    fn the_date_and_the_time_are_those_of_the_zone() {
        // 2025-07-14 22:30 UTC: already the next day in Rome.
        let late = 1_752_532_200.0;
        let rome = Clock::new(Some("Europe/Rome")).unwrap();
        assert_eq!(rome.date(late), (15, 7, 2025));
        assert_eq!(rome.time(late), "00:30");
        assert_eq!(rome.seconds_at(late, 1, 0), Some(1800.0));
        assert_eq!(rome.seconds_at(late, 24, 0), None);
        // In winter the same zone is an hour nearer to UTC.
        assert_eq!(rome.time(1_736_892_000.0), "23:00");
    }
}
