// SPDX-License-Identifier: GPL-3.0-or-later

// The film as a list of segments: the route as it is drawn, the stops and
// the photos at which the drawing waits, and the card at the end.

use crate::Settings;
use crate::intro_times::{IntroMoment, IntroTimes};

// The film stands still on the empty map before the route starts, and on
// the whole route after it ends.
const STILL_BEFORE_S: f64 = 1.0;
const STILL_AFTER_INTRO_S: f64 = 0.4;
const STILL_AFTER_S: f64 = 3.0;
// The share of the drawing time in which the line speeds up, and the same
// share at the end in which it slows down.
const EASE_SHARE: f64 = 0.08;
// The film comes out of black over its first moments.
pub(crate) const FADE_IN_S: f64 = 0.5;

const STOP_S: f64 = 1.4;
const PHOTO_IN_S: f64 = 0.35;
const PHOTO_OUT_S: f64 = 0.3;
const PHOTO_CHANGE_S: f64 = 0.4;
const OUTRO_IN_S: f64 = 0.8;

// Something at a share of the route at which the drawing waits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Wait {
    pub(crate) share: f64,
    pub(crate) what: Waiting,
}

// Each is known by its number among the stops or the groups of photos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Waiting {
    Stop(usize),
    Photos { group: usize, count: u32 },
}

// What one frame shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Moment {
    Intro(IntroMoment),
    // The route drawn up to a share of it; `light` is under 1 while the
    // film comes out of black.
    Route {
        share: f64,
        light: f64,
    },
    // `part` is how much of the stop has passed, `visible` how far its
    // label is.
    Stop {
        stop: usize,
        share: f64,
        part: f64,
        visible: f64,
    },
    Photos {
        group: usize,
        share: f64,
        showing: Showing,
    },
    // `at_s` is the time since the card started, `left_s` until it ends;
    // the card has come in up to `arrived`.
    Outro {
        arrived: f64,
        at_s: f64,
        left_s: f64,
    },
}

// Which photo of a group is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Showing {
    // The first one comes in, or the last one goes out: how far it is there.
    Edge { photo: usize, visible: f64 },
    Whole { photo: usize },
    // A photo gives way to the next one, which is there up to `next`.
    Change { photo: usize, next: f64 },
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Route { first_step: u32 },
    Wait { share: f64, what: Waiting },
    Outro,
}

#[derive(Debug, Clone, Copy)]
struct Segment {
    start: u32,
    frames: u32,
    kind: Kind,
}

pub(crate) struct Timeline {
    fps: f64,
    intro: Option<IntroTimes>,
    still_before_s: f64,
    route_s: f64,
    // Frames of the parts of a showing of photos: in, one photo, the
    // change to the next one, and out.
    photo_in: u32,
    photo: u32,
    photo_change: u32,
    photo_out: u32,
    outro_in: u32,
    segments: Vec<Segment>,
}

impl Timeline {
    // `waits` go in the order of the route.
    pub(crate) fn new(settings: &Settings, intro: Option<IntroTimes>, waits: &[Wait]) -> Self {
        let fps = f64::from(settings.fps);
        let frames = |seconds: f64| (seconds * fps) as u32;
        let mut timeline = Self {
            fps,
            still_before_s: if intro.is_some() {
                STILL_AFTER_INTRO_S
            } else {
                STILL_BEFORE_S
            },
            intro,
            route_s: settings.route_duration_s,
            photo_in: frames(PHOTO_IN_S),
            photo: frames(settings.photo_duration_s),
            photo_change: frames(PHOTO_CHANGE_S),
            photo_out: frames(PHOTO_OUT_S),
            outro_in: frames(OUTRO_IN_S),
            segments: Vec::new(),
        };
        let still_s = timeline.still_before_s + STILL_AFTER_S;
        let steps = ((still_s + settings.route_duration_s) * fps).round_ties_even() as u32;
        let mut waits = waits.iter().peekable();
        let mut first_step = 0;
        for step in 0..steps {
            let share = timeline.route_share(step);
            while let Some(wait) = waits.next_if(|wait| share >= wait.share) {
                timeline.push(step - first_step, Kind::Route { first_step });
                first_step = step;
                let frames = match wait.what {
                    Waiting::Stop(_) => frames(STOP_S).max(2),
                    Waiting::Photos { count, .. } => {
                        timeline.photo_in
                            + count * timeline.photo
                            + (count - 1) * timeline.photo_change
                            + timeline.photo_out
                    }
                };
                let what = wait.what;
                timeline.push(frames, Kind::Wait { share, what });
            }
        }
        timeline.push(steps - first_step, Kind::Route { first_step });
        if settings.outro {
            let frames = timeline.outro_in + frames(settings.outro_duration_s);
            timeline.push(frames, Kind::Outro);
        }
        timeline
    }

    fn push(&mut self, frames: u32, kind: Kind) {
        if frames > 0 {
            let start = self.frame_count();
            self.segments.push(Segment {
                start,
                frames,
                kind,
            });
        }
    }

    pub(crate) fn frame_count(&self) -> u32 {
        self.segments
            .last()
            .map_or_else(|| self.intro_frames(), |last| last.start + last.frames)
    }

    fn intro_frames(&self) -> u32 {
        self.intro.as_ref().map_or(0, IntroTimes::frame_count)
    }

    // The frames worth looking at, each with its name.
    pub(crate) fn moments(&self) -> Vec<(&'static str, u32)> {
        let intro = self.intro.as_ref();
        let mut moments = intro.map_or_else(Vec::new, IntroTimes::moments);
        let first = |segment: &&Segment| matches!(segment.kind, Kind::Route { first_step: 0 });
        let first = self.segments.iter().find(first);
        moments.extend(first.map(|route| ("route_first", route.start)));
        moments
    }

    // When the still picture of the whole route ends, in seconds.
    pub(crate) fn route_end_s(&self) -> f64 {
        let is_route = |segment: &&Segment| matches!(segment.kind, Kind::Route { .. });
        let last = self.segments.iter().rev().find(is_route);
        let end = last.map_or(self.frame_count(), |last| last.start + last.frames);
        f64::from(end) / self.fps
    }

    // When the drawing of the route waits, in seconds, and for what.
    pub(crate) fn waits(&self) -> impl Iterator<Item = (f64, Waiting)> {
        self.segments
            .iter()
            .filter_map(|segment| match segment.kind {
                Kind::Wait { what, .. } => Some((f64::from(segment.start) / self.fps, what)),
                _ => None,
            })
    }

    // The number of the frame shown at a time of the film.
    pub(crate) fn frame_at(&self, at_s: f64) -> u32 {
        // A time given as a number of frames over the frame rate may lie
        // just below that frame.
        const ROUNDING: f64 = 1e-6;
        ((at_s * self.fps + ROUNDING) as u32).min(self.frame_count() - 1)
    }

    pub(crate) fn moment(&self, frame: u32) -> Moment {
        if let Some(intro) = &self.intro
            && frame < intro.frame_count()
        {
            return Moment::Intro(intro.moment(frame));
        }
        let after = self
            .segments
            .partition_point(|segment| segment.start <= frame);
        let segment = self.segments[after - 1];
        let step = frame - segment.start;
        match segment.kind {
            Kind::Route { first_step } => {
                let step = first_step + step;
                Moment::Route {
                    share: self.route_share(step),
                    light: if self.intro.is_some() {
                        1.0
                    } else {
                        (f64::from(step) / self.fps / FADE_IN_S).min(1.0)
                    },
                }
            }
            Kind::Wait { share, what } => match what {
                Waiting::Stop(stop) => {
                    let (come_s, go_s) = (0.2, 0.25);
                    let come = f64::from(step + 1) / (come_s * self.fps);
                    let go = f64::from(segment.frames - step) / (go_s * self.fps);
                    Moment::Stop {
                        stop,
                        share,
                        part: f64::from(step) / f64::from(segment.frames - 1),
                        visible: come.min(go).min(1.0),
                    }
                }
                Waiting::Photos { group, count } => Moment::Photos {
                    group,
                    share,
                    showing: self.showing(step, count),
                },
            },
            Kind::Outro => Moment::Outro {
                arrived: (f64::from(step + 1) / f64::from(self.outro_in.max(1))).min(1.0),
                at_s: f64::from(step) / self.fps,
                left_s: f64::from(segment.frames - 1 - step) / self.fps,
            },
        }
    }

    fn showing(&self, step: u32, count: u32) -> Showing {
        if step < self.photo_in {
            return Showing::Edge {
                photo: 0,
                visible: f64::from(step + 1) / f64::from(self.photo_in + 1),
            };
        }
        let step = step - self.photo_in;
        let each = self.photo + self.photo_change;
        let body = count * each - self.photo_change;
        if step >= body {
            return Showing::Edge {
                photo: count as usize - 1,
                visible: 1.0 - f64::from(step - body + 1) / f64::from(self.photo_out + 1),
            };
        }
        let (photo, step) = ((step / each) as usize, step % each);
        if step < self.photo {
            return Showing::Whole { photo };
        }
        Showing::Change {
            photo,
            next: f64::from(step - self.photo + 1) / f64::from(self.photo_change + 1),
        }
    }

    // How much of the route is drawn at a step of the drawing, from 0 to 1.
    fn route_share(&self, step: u32) -> f64 {
        let at_s = f64::from(step) / self.fps;
        ease((at_s - self.still_before_s) / self.route_s, EASE_SHARE)
    }
}

// A steady pace that is reached and left gently, each in `edge` of the way.
pub(crate) fn ease(share: f64, edge: f64) -> f64 {
    let steady_speed = 1.0 / (1.0 - edge);
    if share <= 0.0 {
        0.0
    } else if share >= 1.0 {
        1.0
    } else if share < edge {
        steady_speed * share * share / (2.0 * edge)
    } else if share > 1.0 - edge {
        1.0 - steady_speed * (1.0 - share).powi(2) / (2.0 * edge)
    } else {
        steady_speed * (share - edge / 2.0)
    }
}

// The same for anything that goes from 0 to 1 and slows down at both ends.
pub(crate) fn smooth(part: f64) -> f64 {
    part * part * (3.0 - 2.0 * part)
}

#[cfg(test)]
mod tests {
    use super::{Moment, Showing, Timeline, Wait, Waiting};
    use crate::Settings;

    fn settings() -> Settings {
        Settings {
            fps: 10,
            route_duration_s: 2.0,
            photo_duration_s: 1.0,
            ..Settings::default()
        }
    }

    #[test]
    fn the_drawing_waits_at_a_stop_and_at_photos_and_goes_on_from_there() {
        let waits = [
            Wait {
                share: 0.5,
                what: Waiting::Stop(0),
            },
            Wait {
                share: 0.5,
                what: Waiting::Photos { group: 0, count: 2 },
            },
        ];
        let plain = Timeline::new(&settings(), None, &[]);
        let film = Timeline::new(&settings(), None, &waits);
        // 1 s still, 2 s of drawing and 3 s still.
        assert_eq!(plain.frame_count(), 60);
        // The stop takes 1.4 s; the photos come in 3 frames, stay for a
        // second each with 4 frames between them, and go in 3.
        assert_eq!(film.frame_count(), 60 + 14 + 3 + 10 + 4 + 10 + 3);
        // The middle of the route is reached in frame 20.
        assert_eq!(film.moment(19), plain.moment(19));
        let Moment::Stop {
            stop, share, part, ..
        } = film.moment(20)
        else {
            panic!("{:?}", film.moment(20));
        };
        assert!((share - 0.5).abs() < 1e-9 && part.abs() < 1e-9 && stop == 0);
        // Its label comes in 0.2 s and goes out in 0.25 s.
        let visible = |frame| match film.moment(frame) {
            Moment::Stop { visible, .. } => visible,
            other => panic!("{other:?}"),
        };
        let shown = [20, 21, 31, 32, 33].map(visible);
        assert_eq!(shown, [0.5, 1.0, 1.0, 0.8, 0.4]);
        let showing = |frame| match film.moment(frame) {
            Moment::Photos { showing, .. } => showing,
            other => panic!("{other:?}"),
        };
        let come_in = Showing::Edge {
            photo: 0,
            visible: 0.25,
        };
        assert_eq!(showing(34), come_in);
        assert_eq!(showing(37), Showing::Whole { photo: 0 });
        assert_eq!(
            showing(47),
            Showing::Change {
                photo: 0,
                next: 0.2
            }
        );
        assert_eq!(showing(51), Showing::Whole { photo: 1 });
        let gone_out = Showing::Edge {
            photo: 1,
            visible: 0.25,
        };
        assert_eq!(showing(63), gone_out);
        assert_eq!(film.moment(64), plain.moment(20));
        assert_eq!(film.moment(103), plain.moment(59));
    }

    #[test]
    fn the_card_at_the_end_follows_the_route() {
        let settings = Settings {
            outro: true,
            outro_duration_s: 2.0,
            ..settings()
        };
        let film = Timeline::new(&settings, None, &[]);
        assert_eq!(film.frame_count(), 60 + 8 + 20);
        assert!(matches!(film.moment(59), Moment::Route { .. }));
        assert_eq!(
            film.moment(61),
            Moment::Outro {
                arrived: 0.25,
                at_s: 0.1,
                left_s: 2.6
            }
        );
        assert_eq!(
            film.moment(87),
            Moment::Outro {
                arrived: 1.0,
                at_s: 2.7,
                left_s: 0.0
            }
        );
        assert_eq!(film.frame_at(0.3), 3);
        assert_eq!(film.frame_at(1000.0), 87);
    }
}
