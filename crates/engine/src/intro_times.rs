// SPDX-License-Identifier: GPL-3.0-or-later

// The intro in time: the country stands still, the camera flies down to the
// route, with a pause over the region on its way, the peaks around the route
// come in, and the picture dissolves into the map of the route.

use crate::Settings;
use crate::timeline::{ease, smooth};

const COUNTRY_S: f64 = 2.4;
const DISSOLVE_S: f64 = 1.0;
// The share of the flight in which the camera speeds up, and the same share
// in which it slows down: a long run-up and long braking.
const FLIGHT_EASE_SHARE: f64 = 0.3;

// What comes in does so one turn after another, each in COME_IN_S.
const FIRST_IN_REGION_S: f64 = 0.3;
const FIRST_BY_ROUTE_S: f64 = 0.2;
const NEXT_TURN_S: f64 = 0.22;
const COME_IN_S: f64 = 0.4;
// Over the region it goes out again before the camera flies on.
const GO_OUT_S: f64 = 0.35;
// How long both shows last with one turn, unless the settings say how long
// everything stays.
const REGION_S: f64 = 2.35;
const BY_ROUTE_S: f64 = 1.4;

// What the camera stops for over the region.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stopover {
    // Where on its way it stops, from 0 to 1.
    pub(crate) way: f64,
    // How many turns the places and peaks come in.
    pub(crate) turns: u32,
}

#[derive(Debug)]
pub(crate) struct IntroTimes {
    fps: f64,
    stopover: Option<Stopover>,
    peaks: u32,
    // Frames of each part: the country, the flight to the region and on to
    // the route with the pause between them, the peaks around the route and
    // the dissolve.
    country: u32,
    to_region: u32,
    pause: u32,
    to_route: u32,
    arrival: u32,
    dissolve: u32,
}

// What one frame of the intro shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct IntroMoment {
    // Where the camera is, from 0 over the country to 1 over the route, and
    // when it got there, in seconds since the film started.
    pub(crate) way: f64,
    pub(crate) at_s: f64,
    // Whether the mark of the start calls for attention.
    pub(crate) calls: bool,
    pub(crate) region: Option<Show>,
    pub(crate) by_route: Option<Show>,
    // How far the map of the route has come in, from 0 to 1.
    pub(crate) route: f64,
}

// A show of places and peaks at one time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Show {
    since_first_s: f64,
    // How much of everything is still there, from 0 to 1.
    left: f64,
}

impl Show {
    // How far what comes in at a turn has come, and how visible it is.
    pub(crate) fn come_in(&self, turn: u32) -> (f64, f64) {
        let since_s = self.since_first_s - NEXT_TURN_S * f64::from(turn);
        let come = smooth((since_s / COME_IN_S).clamp(0.0, 1.0));
        (come, come * self.left)
    }
}

impl IntroTimes {
    // `peaks` come in by the route, one at a turn.
    pub(crate) fn new(settings: &Settings, stopover: Option<Stopover>, peaks: u32) -> Self {
        let fps = f64::from(settings.fps);
        let frames = |seconds: f64| (seconds * fps) as u32;
        let flight = frames(settings.intro_duration_s).max(1);
        // The camera stops only between two frames of the flight.
        let stopover = stopover.filter(|_| flight > 1);
        let to_region = stopover.map_or(flight, |stopover| {
            let until_stop = f64::from(flight) * stopover.way;
            (until_stop.round_ties_even() as u32).clamp(1, flight - 1)
        });
        let mut times = Self {
            fps,
            stopover,
            peaks,
            country: frames(COUNTRY_S),
            to_region,
            pause: 0,
            to_route: flight - to_region,
            arrival: 0,
            dissolve: frames(DISSOLVE_S),
        };
        // With a time asked for, everything stays fully visible that long.
        let show = |stay_s: Option<f64>, first_s: f64, turns: u32, usual_s: f64| {
            stay_s.map_or_else(
                || frames(usual_s + NEXT_TURN_S * f64::from(turns - 1)),
                |stay_s| times.all_in(first_s, turns) + (stay_s * fps + 0.5) as u32,
            )
        };
        let pause = stopover.map_or(0, |stopover| {
            let stay_s = settings.intro_region_label_s;
            let show = show(stay_s, FIRST_IN_REGION_S, stopover.turns, REGION_S);
            // The usual time has the going out in it.
            show + stay_s.map_or(0, |_| times.go_out())
        });
        let arrival = if peaks > 0 {
            show(
                settings.intro_route_label_s,
                FIRST_BY_ROUTE_S,
                peaks,
                BY_ROUTE_S,
            )
        } else {
            0
        };
        (times.pause, times.arrival) = (pause, arrival);
        times
    }

    // The frame of a show in which its last turn is first fully there.
    fn all_in(&self, first_s: f64, turns: u32) -> u32 {
        // A whole number of frames may come out just above it.
        const ROUNDING: f64 = 1e-6;
        let last_s = first_s + COME_IN_S + NEXT_TURN_S * f64::from(turns - 1);
        (last_s * self.fps - ROUNDING).ceil() as u32
    }

    fn go_out(&self) -> u32 {
        (GO_OUT_S * self.fps).ceil() as u32
    }

    fn arrived(&self) -> u32 {
        self.country + self.to_region + self.pause + self.to_route
    }

    pub(crate) fn frame_count(&self) -> u32 {
        self.arrived() + self.arrival + self.dissolve
    }

    pub(crate) fn moment(&self, frame: u32) -> IntroMoment {
        // The camera where it is in a frame of the film.
        let flying = |frame: u32, way: f64| IntroMoment {
            way,
            at_s: f64::from(frame) / self.fps,
            calls: frame < self.country + (self.to_region + self.to_route) / 4,
            region: None,
            by_route: None,
            route: 0.0,
        };
        let seconds = |frames: u32| f64::from(frames) / self.fps;
        let stop = self.stopover.map_or(1.0, |stopover| stopover.way);
        let pause_from = self.country + self.to_region;
        if frame < self.country {
            return flying(frame, 0.0);
        }
        if frame < pause_from {
            let part = f64::from(frame - self.country + 1) / f64::from(self.to_region);
            return flying(frame, stop * ease(part, FLIGHT_EASE_SHARE));
        }
        if frame < pause_from + self.pause {
            let step = frame - pause_from;
            let left_s = seconds(self.pause - 1 - step);
            return IntroMoment {
                region: Some(Show {
                    since_first_s: seconds(step) - FIRST_IN_REGION_S,
                    left: (left_s / GO_OUT_S).min(1.0),
                }),
                ..flying(pause_from - 1, stop)
            };
        }
        let arrived = self.arrived();
        if frame < arrived {
            let step = frame - pause_from - self.pause + 1;
            let part = f64::from(step) / f64::from(self.to_route);
            let way = stop + (1.0 - stop) * ease(part, FLIGHT_EASE_SHARE);
            return flying(frame, way);
        }
        // The peaks stay as they are while the map of the route comes in.
        let step = (frame - arrived).min(self.arrival.saturating_sub(1));
        let dissolved = (frame + 1).saturating_sub(arrived + self.arrival);
        IntroMoment {
            by_route: Some(Show {
                since_first_s: seconds(step) - FIRST_BY_ROUTE_S,
                left: 1.0,
            }),
            route: f64::from(dissolved) / f64::from(self.dissolve),
            ..flying(arrived - 1, 1.0)
        }
    }

    // The frames worth looking at, each with its name.
    pub(crate) fn moments(&self) -> Vec<(&'static str, u32)> {
        let mut moments = Vec::new();
        if let Some(stopover) = self.stopover {
            let start = self.country + self.to_region;
            let all_in = self.all_in(FIRST_IN_REGION_S, stopover.turns);
            moments.push(("region_all_in", start + all_in));
            moments.push(("region_peaks", start + self.pause - 1 - self.go_out()));
        }
        let arrived = self.arrived() - 1;
        if self.peaks > 0 {
            moments.push(("intro_arrived", arrived));
            let all_in = self.all_in(FIRST_BY_ROUTE_S, self.peaks);
            moments.push(("arrival_all_in", arrived + 1 + all_in));
        }
        moments.push(("intro_last", arrived + self.arrival));
        moments
    }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "a panic is how a test fails")]
mod tests {
    use super::{IntroTimes, Stopover};
    use crate::Settings;

    fn times(settings: &Settings, turns: u32, peaks: u32) -> IntroTimes {
        let stopover = (turns > 0).then_some(Stopover { way: 0.4, turns });
        IntroTimes::new(settings, stopover, peaks)
    }

    #[test]
    fn the_camera_waits_flies_stops_and_flies_on() {
        let settings = Settings {
            fps: 10,
            intro_duration_s: 2.0,
            ..Settings::default()
        };
        let times = times(&settings, 3, 2);
        // 2.4 s of the country, 0.8 s to the region, 2.79 s there, 1.2 s to
        // the route, 1.62 s of its peaks and 1 s of dissolve.
        let parts = [24, 8, 27, 12, 16, 10];
        assert_eq!(times.frame_count(), parts.iter().sum::<u32>());
        let way = |frame| times.moment(frame).way;
        assert!(way(0) <= 0.0 && way(23) <= 0.0 && way(24) > 0.0);
        assert!((24..31).all(|frame| way(frame) < way(frame + 1)));
        // It halts for the whole show and goes on from there.
        assert!((31..59).all(|frame| (way(frame) - 0.4).abs() < 1e-9));
        assert!((58..70).all(|frame| way(frame) < way(frame + 1)));
        assert!((70..97).all(|frame| (way(frame) - 1.0).abs() < 1e-9));
        // The mark of the start calls in the first quarter of the flight.
        assert!(times.moment(28).calls && !times.moment(29).calls);

        // While it halts, the picture is that of its last frame on the way.
        let at_s = |frame| times.moment(frame).at_s;
        assert!((at_s(40) - 3.1).abs() < 1e-9 && (at_s(80) - 7.0).abs() < 1e-9);
        let has_region = |frame| times.moment(frame).region.is_some();
        assert!(!has_region(31) && has_region(32) && has_region(58) && !has_region(59));

        let visible = |frame: u32, turn| {
            let show = times.moment(frame).region.unwrap();
            show.come_in(turn).1
        };
        assert!(visible(35, 0) <= 0.0 && visible(36, 0) > 0.0);
        assert!(visible(39, 0) >= 1.0 && visible(39, 1) < 1.0);
        assert!(visible(58, 0) <= 0.0 && visible(54, 2) >= 1.0);
        let last_peak = |frame: u32| times.moment(frame).by_route.unwrap().come_in(1).1;
        assert!(
            last_peak(75) <= 0.0
                && last_peak(76) > 0.0
                && last_peak(86) >= 1.0
                && last_peak(96) >= 1.0
        );
        let route = |frame| times.moment(frame).route;
        assert!(route(86) <= 0.0 && (route(87) - 0.1).abs() < 1e-9);
        assert!((route(96) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_show_has_everything_in_for_the_time_asked_for() {
        for (fps, stay_s) in [(5, 2.0), (25, 0.5), (60, 4.0)] {
            let settings = Settings {
                fps,
                intro_region_label_s: Some(stay_s),
                intro_route_label_s: Some(stay_s),
                ..Settings::default()
            };
            let times = times(&settings, 6, 4);
            let frames = times.moments();
            let at = |name| frames.iter().find(|(known, _)| *known == name).unwrap().1;
            let asked = (stay_s * f64::from(fps)).round() as u32;
            for (first, last) in [
                ("region_all_in", "region_peaks"),
                ("arrival_all_in", "intro_last"),
            ] {
                assert_eq!(at(last) - at(first) + 1, asked, "{first} at {fps}");
            }
            let last_turn = |frame: u32| times.moment(frame).region.unwrap().come_in(5).1;
            let (first, last) = (at("region_all_in"), at("region_peaks"));
            assert!(last_turn(first - 1) < 1.0 && last_turn(first) > 0.999_999);
            assert!(last_turn(last) > 0.999_999 && last_turn(last + 1) < 1.0);
        }
    }

    #[test]
    fn a_flight_of_one_frame_has_no_stop() {
        let settings = Settings {
            fps: 5,
            intro_duration_s: 0.2,
            ..Settings::default()
        };
        let times = times(&settings, 3, 0);
        assert_eq!(times.frame_count(), 12 + 1 + 5);
        assert_eq!(times.moments(), [("intro_last", 12)]);
    }
}
