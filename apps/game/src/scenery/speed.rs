//! The speed of each kart, on a wooden flip clock behind its driver.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use track::GRID_PLACES;

use super::{Model, shown_if};
use crate::on_screen::OnScreen;

/// Between two digits, for a digit of size one.
const APART: f32 = 0.96;
/// The hundreds, the tens and the units, each with its column.
const DIGITS: [(usize, f32); 3] = [(100, -APART), (10, 0.0), (1, APART)];
/// How far the leaf that falls is in front of the others.
const IN_FRONT: f32 = 0.07;
/// How long a leaf falls, in seconds.
const FALL: f32 = 0.14;
/// How long a speed stays, its fall included, so that it can be read.
const STAY: f32 = 0.25;

/// The digits, then a blank.
const BLANK: usize = 10;

/// The top and the bottom of each face, in the light of each place.
pub(super) type Leaves<T> = [[[T; 2]; BLANK + 1]; GRID_PLACES];

#[derive(Resource)]
pub(crate) struct Faces(Leaves<Handle<Mesh>>);

impl Faces {
    pub(super) fn new(leaves: Leaves<Mesh>, mut keep: impl FnMut(Mesh) -> Handle<Mesh>) -> Self {
        Self(leaves.map(|faces| faces.map(|halves| halves.map(&mut keep))))
    }

    fn mesh(&self, place: usize, (face, half): (usize, Half)) -> Mesh3d {
        Mesh3d(self.0[place][face][half as usize].clone())
    }

    /// Those of a kart that stands still.
    pub(super) fn leaves(
        &self,
        place: usize,
    ) -> impl Iterator<Item = (Leaf, Mesh3d, Transform, Visibility)> {
        let hung = [Hung::Top, Hung::Bottom, Hung::Falling];
        let leaves = DIGITS
            .into_iter()
            .flat_map(move |(worth, column)| hung.map(move |hung| (Leaf { worth, hung }, column)));
        leaves.map(move |(leaf, column)| {
            let pose = leaf.pose(&Fall::default());
            let shape = pose.map_or((BLANK, Half::Top), |pose| pose.shape);
            let front = if leaf.hung == Hung::Falling {
                IN_FRONT
            } else {
                0.0
            };
            (
                leaf,
                self.mesh(place, shape),
                Transform::from_xyz(column, front, 0.0),
                shown_if(pose.is_some()),
            )
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Half {
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hung {
    Top,
    Bottom,
    /// From the top to the bottom, while the digit changes.
    Falling,
}

/// A half of a digit.
#[derive(Clone, Copy, Component, Debug)]
pub(crate) struct Leaf {
    /// Of its digit, in km/h.
    worth: usize,
    hung: Hung,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    shape: (usize, Half),
    /// Around the pin, in radians, from where it lies flat.
    angle: f32,
}

impl Leaf {
    /// Nothing is in front of the first digit.
    fn face(self, speed: usize) -> usize {
        if speed >= self.worth || self.worth == 1 {
            speed / self.worth % 10
        } else {
            BLANK
        }
    }

    fn pose(self, fall: &Fall) -> Option<Pose> {
        let (before, now) = (self.face(fall.before), self.face(fall.now));
        let is_falling = before != now && fall.age < FALL;
        let flat = |face, half| Pose {
            shape: (face, half),
            angle: 0.0,
        };
        match self.hung {
            Hung::Top => Some(flat(now, Half::Top)),
            Hung::Bottom => Some(flat(if is_falling { before } else { now }, Half::Bottom)),
            Hung::Falling if !is_falling => None,
            Hung::Falling => {
                // It starts slowly, as what falls does.
                let turned = (fall.age / FALL).powi(2) * 2.0;
                Some(if turned < 1.0 {
                    Pose {
                        angle: turned * FRAC_PI_2,
                        ..flat(before, Half::Top)
                    }
                } else {
                    Pose {
                        angle: (turned - 2.0) * FRAC_PI_2,
                        ..flat(now, Half::Bottom)
                    }
                })
            }
        }
    }
}

/// From a speed to the next, in km/h.
#[derive(Debug, Default)]
struct Fall {
    before: usize,
    now: usize,
    /// In seconds.
    age: f32,
}

impl Fall {
    fn follow(&mut self, speed: usize, elapsed: f32) {
        self.age += elapsed;
        if self.age >= STAY && speed != self.now {
            *self = Self {
                before: self.now,
                now: speed,
                age: 0.0,
            };
        }
    }
}

#[derive(Component, Debug)]
pub(crate) struct Clock {
    model: Model,
    fall: Fall,
}

impl Clock {
    pub(super) fn of(model: Model) -> Self {
        Self {
            model,
            fall: Fall::default(),
        }
    }
}

/// In whole km/h, backwards too, up to what three digits can tell.
fn kilometres_per_hour(speed: f32) -> usize {
    (speed.abs() * 3.6).round().min(999.0) as usize
}

pub(crate) fn tell(
    on_screen: OnScreen,
    faces: Res<Faces>,
    time: Res<Time>,
    mut clocks: Query<(&mut Clock, &Children)>,
    mut leaves: Query<(&Leaf, &mut Mesh3d, &mut Transform, &mut Visibility)>,
) {
    let Some(seen) = on_screen.seen() else { return };
    let race = seen.race();
    for (id, kart) in race.karts() {
        let place = id.index();
        let speed = kilometres_per_hour(kart.body().speed());
        for (mut clock, parts) in &mut clocks {
            if clock.model.place != place || !clock.model.is_in(race) {
                continue;
            }
            clock.fall.follow(speed, time.delta_secs());
            for part in parts {
                let Ok((leaf, mut shape, mut at, mut shown)) = leaves.get_mut(*part) else {
                    continue;
                };
                let pose = leaf.pose(&clock.fall);
                shown.set_if_neq(shown_if(pose.is_some()));
                if let Some(pose) = pose {
                    shape.set_if_neq(faces.mesh(place, pose.shape));
                    let turned = at.with_rotation(Quat::from_rotation_x(pose.angle));
                    at.set_if_neq(turned);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNITS: usize = 1;

    fn read(speed: f32) -> String {
        let speed = kilometres_per_hour(speed);
        let faces = DIGITS.map(|(worth, _)| {
            let hung = Hung::Top;
            Leaf { worth, hung }.face(speed)
        });
        let digits = faces.iter().filter(|face| **face != BLANK);
        digits.map(ToString::to_string).collect()
    }

    #[test]
    fn a_clock_tells_the_speed_without_useless_zeros() {
        assert_eq!(read(0.0), "0");
        assert_eq!(read(-2.5), "9");
        assert_eq!(read(25.0), "90");
        assert_eq!(read(30.0), "108");
        assert_eq!(read(1000.0), "999");
    }

    #[test]
    fn a_speed_stays_long_enough_to_be_read() {
        let mut fall = Fall::default();
        fall.follow(83, STAY);
        fall.follow(84, STAY / 2.0);
        assert_eq!(fall.now, 83);
        fall.follow(85, STAY / 2.0);
        assert_eq!((fall.before, fall.now), (83, 85));
    }

    #[test]
    fn the_old_top_falls_and_becomes_the_new_bottom() {
        let at = |age, worth, hung| {
            let (before, now) = (83, 84);
            let pose = Leaf { worth, hung }.pose(&Fall { before, now, age });
            pose.map(|pose| (pose.shape, pose.angle))
        };
        let begun = at(0.0, UNITS, Hung::Falling);
        assert_eq!(begun, Some(((3, Half::Top), 0.0)));
        assert_eq!(at(0.0, UNITS, Hung::Top), Some(((4, Half::Top), 0.0)));
        assert_eq!(at(0.0, UNITS, Hung::Bottom), Some(((3, Half::Bottom), 0.0)));

        let (shape, angle) = at(FALL * 0.99, UNITS, Hung::Falling).unwrap_or(((0, Half::Top), 9.0));
        assert_eq!(shape, (4, Half::Bottom));
        assert!((-0.1..0.0).contains(&angle), "{angle}");

        assert_eq!(at(FALL, UNITS, Hung::Falling), None);
        assert_eq!(
            at(FALL, UNITS, Hung::Bottom),
            Some(((4, Half::Bottom), 0.0))
        );
        assert_eq!(at(0.0, 10, Hung::Falling), None, "the tens did not change");
    }
}
