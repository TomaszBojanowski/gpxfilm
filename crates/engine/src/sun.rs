// SPDX-License-Identifier: GPL-3.0-or-later

// 2000-01-01 12:00 UTC, from which the formulas count days.
const EPOCH_UNIX_S: f64 = 946_728_000.0;
const SECONDS_PER_DAY: f64 = 86_400.0;

// Where the sun stands over a place: degrees from north and above the
// ground, by the approximate formulas of the Astronomical Almanac.
pub(crate) fn position_deg((latitude, longitude): (f64, f64), unix_s: f64) -> (f64, f64) {
    let days = (unix_s - EPOCH_UNIX_S) / SECONDS_PER_DAY;
    let anomaly = (357.528 + 0.985_600_3 * days)
        .rem_euclid(360.0)
        .to_radians();
    let mean_longitude = (280.460 + 0.985_647_4 * days).rem_euclid(360.0);
    let ecliptic =
        (mean_longitude + 1.915 * anomaly.sin() + 0.020 * (2.0 * anomaly).sin()).to_radians();
    let tilt = (23.439 - 0.000_000_4 * days).to_radians();
    let ascension = (tilt.cos() * ecliptic.sin()).atan2(ecliptic.cos());
    let declination = (tilt.sin() * ecliptic.sin()).asin();
    let sidereal_h = (18.697_374_558 + 24.065_709_824_419_08 * days).rem_euclid(24.0);
    let hour_angle = (sidereal_h * 15.0 + longitude).to_radians() - ascension;
    let latitude = latitude.to_radians();
    let altitude = (latitude.sin() * declination.sin()
        + latitude.cos() * declination.cos() * hour_angle.cos())
    .asin();
    let azimuth = (-hour_angle.sin())
        .atan2(declination.tan() * latitude.cos() - latitude.sin() * hour_angle.cos());
    (
        azimuth.to_degrees().rem_euclid(360.0),
        altitude.to_degrees(),
    )
}

#[cfg(test)]
mod tests {
    use super::position_deg;

    #[test]
    fn the_sun_stands_in_the_east_in_the_west_and_in_the_north() {
        // A morning in the Tatras, an evening in the Dolomites and a summer
        // noon in Sydney, as the Python program 0.2.1 has them.
        for (place, unix_s, azimuth, altitude) in [
            ((49.25, 20.0), 1_757_141_100.0, 110.923, 25.083),
            ((46.6, 12.3), 1_752_508_800.0, 271.984, 28.494),
            ((-33.9, 151.2), 1_735_696_800.0, 358.405, 79.084),
        ] {
            let sun = position_deg(place, unix_s);
            assert!(
                (sun.0 - azimuth).abs() < 0.001 && (sun.1 - altitude).abs() < 0.001,
                "{sun:?}"
            );
        }
    }
}
