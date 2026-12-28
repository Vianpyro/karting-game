//! What turns on the karts as they move: their wheels, and the key of the wind-up one.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::toys::Toy;

/// In turns for each metre.
const KEY: f32 = 0.06;
/// Further than any kart goes in a frame. The kart was put somewhere else.
const JUMP: f32 = 3.0;

/// The shapes of a kart, worked out beside the game.
pub(super) struct Built {
    pub(super) shape: Mesh,
    /// Each one with where it goes on the kart.
    pub(super) rolling: Vec<(Rolling, Vec3, Mesh)>,
    /// Where the middle digit of the speed goes.
    pub(super) speed: Transform,
    pub(super) flames: &'static [Transform],
}

impl Built {
    pub(super) fn new(toy: Toy) -> Self {
        let kart = toy.kart;
        let wheels = kart.wheels.iter().enumerate().map(|(n, wheel)| {
            // The axle is as high as the wheel is large.
            let radius = wheel.at.y;
            let rolling = if n < 2 {
                Rolling::Front { radius }
            } else {
                Rolling::Rear { radius }
            };
            (rolling, wheel)
        });
        let key = kart.key.iter().map(|key| (Rolling::Key, key));
        Self {
            shape: toy.closed(),
            rolling: wheels
                .chain(key)
                .map(|(rolling, part)| (rolling, part.at, toy.turning(part)))
                .collect(),
            speed: kart.speed,
            flames: kart.flames,
        }
    }
}

/// A part that turns when its kart moves.
#[derive(Clone, Copy, Component, Debug)]
pub(crate) enum Rolling {
    Front { radius: f32 },
    Rear { radius: f32 },
    Key,
}

/// How far a wheel moves below and above its place on the kart.
const TRAVEL: f32 = 0.12;

/// How far a kart has rolled, where its front wheels point and the ground under them.
#[derive(Clone, Component, Debug, Default)]
pub(crate) struct Rolls {
    before: Option<Transform>,
    /// In metres.
    distance: f32,
    /// In radians, to the right.
    steer: f32,
    /// A point of the road, and what is up from there.
    road: Option<(Vec3, Vec3)>,
}

impl Rolls {
    pub(super) fn stand(&mut self, steer: f32, road: Vec3, up: Vec3) {
        self.steer = steer;
        self.road = Some((road, up));
    }

    fn follow(&mut self, now: &Transform) {
        let Some(before) = self.before.replace(*now) else {
            return;
        };
        let moved = now.translation - before.translation;
        if moved.length() <= JUMP {
            self.distance += moved.dot(*now.forward());
        }
    }

    /// How much higher than usual a wheel is on its kart, to stay on the road.
    fn lift(&self, kart: &Transform, wheel: Vec3) -> f32 {
        let Some((road, up)) = self.road else {
            return 0.0;
        };
        let under = kart.transform_point(wheel.with_y(0.0));
        ((road - under).dot(up)).clamp(-TRAVEL, TRAVEL)
    }

    fn turn(&self, part: Rolling) -> Quat {
        let rolled = |radius: f32| Quat::from_rotation_x(-(self.distance / radius) % TAU);
        match part {
            Rolling::Front { radius } => Quat::from_rotation_y(-self.steer) * rolled(radius),
            Rolling::Rear { radius } => rolled(radius),
            Rolling::Key => Quat::from_rotation_z(-(TAU * KEY * self.distance) % TAU),
        }
    }
}

pub(crate) fn roll(
    mut karts: Query<(&Transform, &mut Rolls, &Children), Without<Rolling>>,
    mut parts: Query<(&Rolling, &mut Transform)>,
) {
    for (at, mut rolls, children) in &mut karts {
        rolls.follow(at);
        for child in children {
            if let Ok((part, mut transform)) = parts.get_mut(*child) {
                let rotation = rolls.turn(*part);
                let mut turned = transform.with_rotation(rotation);
                if let Rolling::Front { radius } | Rolling::Rear { radius } = part {
                    turned.translation.y = radius + rolls.lift(at, turned.translation);
                }
                transform.set_if_neq(turned);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use sim::{Entrant, Vehicle};

    use super::*;
    use crate::scenery::toys::kart_of;
    use crate::settings::Look;

    #[test]
    fn a_wheel_rolls_forward_without_sliding() {
        let mut rolls = Rolls::default();
        rolls.follow(&Transform::default());
        rolls.follow(&Transform::from_xyz(0.0, 0.0, -0.4 * PI / 2.0));
        let top = rolls.turn(Rolling::Rear { radius: 0.4 }) * Vec3::Y;
        assert!(top.distance(Vec3::NEG_Z) < 1e-3, "{top}");
    }

    #[test]
    fn the_front_wheels_point_where_the_driver_turns_them() {
        let mut rolls = Rolls::default();
        rolls.stand(0.2, Vec3::ZERO, Vec3::Y);
        let ahead = |part| rolls.turn(part) * Vec3::NEG_Z;
        assert!(ahead(Rolling::Front { radius: 0.4 }).x > 0.15);
        assert_eq!(ahead(Rolling::Rear { radius: 0.4 }), Vec3::NEG_Z);
    }

    #[test]
    fn wheels_stay_on_the_road_when_the_kart_leans() {
        let mut rolls = Rolls::default();
        let wheel = Vec3::new(0.8, 0.4, -0.7);
        assert_eq!(rolls.lift(&Transform::IDENTITY, wheel), 0.0);
        rolls.stand(0.0, Vec3::ZERO, Vec3::Y);
        let leaning = Transform::from_rotation(Quat::from_rotation_z(-0.06));
        assert!((rolls.lift(&leaning, wheel) - 0.8 * 0.06).abs() < 1e-3);
        let flying = Transform::from_xyz(0.0, 2.0, 0.0);
        assert_eq!(rolls.lift(&flying, wheel), -TRAVEL);
    }

    #[test]
    fn only_the_wheels_in_front_steer() {
        let shapes = (0..4).map(|n| Built::new(Toy::of(n, Entrant::of_place(n), Look::Workshop)));
        for (rolling, at, _) in shapes.flat_map(|kart| kart.rolling) {
            let steers = matches!(rolling, Rolling::Front { .. });
            let is_wheel = !matches!(rolling, Rolling::Key);
            assert_eq!(steers, is_wheel && at.z < 0.0, "{rolling:?} at {at}");
        }
    }

    #[test]
    fn the_wheels_that_are_drawn_are_those_that_drive() {
        for vehicle in Vehicle::ALL {
            let drawn = kart_of(*vehicle).wheels.iter().map(|wheel| wheel.at);
            for (drawn, driven) in drawn.zip(&vehicle.chassis().wheels) {
                let axle = driven.at.with_y(driven.radius);
                assert!(drawn.distance(axle) < 1e-3, "{vehicle:?} {drawn} {axle}");
            }
        }
    }

    #[test]
    fn a_kart_put_somewhere_else_keeps_its_wheels() {
        let mut rolls = Rolls::default();
        rolls.follow(&Transform::default());
        rolls.follow(&Transform::from_xyz(0.0, 0.0, -1.0));
        rolls.follow(&Transform::from_xyz(50.0, 0.0, 0.0));
        assert_eq!(rolls.distance, 1.0);
    }
}
