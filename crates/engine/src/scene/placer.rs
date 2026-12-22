// SPDX-License-Identifier: GPL-3.0-or-later

use crate::sprite::Align;

// A rectangle of the frame in design units.
#[derive(Debug, Clone, Copy)]
pub(in crate::scene) struct Room {
    pub(in crate::scene) left: f64,
    pub(in crate::scene) top: f64,
    pub(in crate::scene) right: f64,
    pub(in crate::scene) bottom: f64,
}

impl Room {
    pub(in crate::scene) fn new(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub(in crate::scene) fn middle(&self) -> (f64, f64) {
        (
            f64::midpoint(self.left, self.right),
            f64::midpoint(self.top, self.bottom),
        )
    }

    pub(in crate::scene) fn grown(&self, by: f64) -> Self {
        Self::new(
            self.left - by,
            self.top - by,
            self.right + by,
            self.bottom + by,
        )
    }

    pub(in crate::scene) fn holds(&self, (x, y): (f64, f64)) -> bool {
        self.left < x && x < self.right && self.top < y && y < self.bottom
    }

    pub(in crate::scene) fn contains(&self, other: &Self) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
    }

    // The area of what two rooms share.
    pub(in crate::scene) fn overlap(&self, other: &Self) -> f64 {
        let across = self.right.min(other.right) - self.left.max(other.left);
        let down = self.bottom.min(other.bottom) - self.top.max(other.top);
        across.max(0.0) * down.max(0.0)
    }

    // A square around a point.
    pub(in crate::scene) fn around((x, y): (f64, f64), reach: f64) -> Self {
        Self::new(x - reach, y - reach, x + reach, y + reach)
    }
}

// Labels of the map stay within this part of the frame.
pub(super) const MAP: Room = Room {
    left: 700.0,
    top: 64.0,
    right: 1856.0,
    bottom: 1016.0,
};
// Two labels are at least this far apart.
pub(super) const APART: f64 = 8.0;
// How much a label is drawn to the side of its point that looks away from
// the middle of the route.
const OUTWARD: f64 = 18.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    East,
    West,
    NorthEast,
    SouthEast,
    NorthWest,
    SouthWest,
    South,
    North,
}

impl Side {
    const ALL: [Self; 8] = [
        Self::East,
        Self::West,
        Self::NorthEast,
        Self::SouthEast,
        Self::NorthWest,
        Self::SouthWest,
        Self::South,
        Self::North,
    ];

    // Where it lies, and how much less it is liked than the east.
    fn direction(self) -> (f64, f64, f64) {
        match self {
            Self::East => (1.0, 0.0, 0.0),
            Self::West => (-1.0, 0.0, 4.0),
            Self::NorthEast => (0.7, -0.7, 6.0),
            Self::SouthEast => (0.7, 0.7, 6.0),
            Self::NorthWest => (-0.7, -0.7, 9.0),
            Self::SouthWest => (-0.7, 0.7, 9.0),
            Self::South => (0.0, 1.0, 14.0),
            Self::North => (0.0, -1.0, 14.0),
        }
    }
}

// Where to look for the place of a label.
#[derive(Clone, Copy)]
pub(super) struct Search<'a> {
    pub(super) sides: &'a [Side],
    // How far from its point, the nearest first.
    pub(super) distances: &'a [f64],
    // The least gap to the route; in each next round the share of it in
    // `rounds` is enough.
    pub(super) gap: f64,
    pub(super) rounds: &'a [f64],
}

impl Search<'_> {
    pub(super) const WIDE: Self = Search {
        sides: &Side::ALL,
        distances: &[20.0, 30.0, 44.0, 62.0, 84.0, 110.0, 140.0],
        gap: 13.0,
        rounds: &[1.0, 0.5, 0.0],
    };
}

// Finds places for labels near their points, away from the route and from
// each other.
#[derive(Clone)]
pub(super) struct Placer<'a> {
    route: &'a [(f64, f64)],
    middle: (f64, f64),
    taken: Vec<Room>,
}

impl<'a> Placer<'a> {
    pub(in crate::scene) fn new(route: &'a [(f64, f64)], taken: Vec<Room>) -> Self {
        let mean =
            |of: fn(&(f64, f64)) -> f64| route.iter().map(of).sum::<f64>() / route.len() as f64;
        Self {
            route,
            middle: (mean(|point| point.0), mean(|point| point.1)),
            taken,
        }
    }

    pub(super) fn take(&mut self, room: Room) {
        self.taken.push(room);
    }

    // How far a rectangle is from the route.
    pub(super) fn gap(&self, room: &Room) -> f64 {
        self.route
            .iter()
            .map(|&(x, y)| {
                let across = (room.left - x).max(x - room.right).max(0.0);
                let down = (room.top - y).max(y - room.bottom).max(0.0);
                across.hypot(down)
            })
            .fold(f64::INFINITY, f64::min)
    }

    pub(super) fn is_free(&self, room: &Room) -> bool {
        self.taken.iter().all(|taken| room.overlap(taken) <= 0.0)
    }

    // Takes the best free place for a label of the given size near a
    // point, and tells how to align its lines; None when there is none.
    pub(super) fn place(
        &mut self,
        (x, y): (f64, f64),
        (width, height): (f64, f64),
        search: &Search,
    ) -> Option<(Room, Align)> {
        let (out_x, out_y) = (x - self.middle.0, y - self.middle.1);
        let out = out_x.hypot(out_y).max(1e-6);
        // The edge of the label nearest to the point, along one axis.
        let start = |at: f64, towards: f64, size: f64, distance: f64| {
            if towards > 0.0 {
                at + towards * distance
            } else if towards < 0.0 {
                at + towards * distance - size
            } else {
                at - size / 2.0
            }
        };
        let (room, align) = search.rounds.iter().find_map(|round| {
            let mut best: Option<(f64, Room, Align)> = None;
            for &distance in search.distances {
                for side in Side::ALL {
                    if !search.sides.contains(&side) {
                        continue;
                    }
                    let (to_x, to_y, dislike) = side.direction();
                    let left = start(x, to_x, width, distance);
                    let top = start(y, to_y, height, distance);
                    let room = Room::new(left, top, left + width, top + height);
                    if !MAP.contains(&room)
                        || !self.is_free(&room.grown(APART))
                        || self.gap(&room) < search.gap * round
                    {
                        continue;
                    }
                    let outward = (to_x * out_x + to_y * out_y) / (out * to_x.hypot(to_y));
                    let score = distance + dislike + OUTWARD * (1.0 - outward);
                    if best.as_ref().is_none_or(|(best, ..)| score < *best) {
                        let align = if to_x > 0.0 {
                            Align::Left
                        } else if to_x < 0.0 {
                            Align::Right
                        } else {
                            Align::Centre
                        };
                        best = Some((score, room, align));
                    }
                }
            }
            best.map(|(_, room, align)| (room, align))
        })?;
        self.take(room);
        Some((room, align))
    }
}
