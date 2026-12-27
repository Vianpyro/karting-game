//! What turns on the karts as they move: their wheels, and the key of the wind-up one.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::toys::Toy;

/// Between the wheels in front and those behind.
const BASE: f32 = 1.5;
/// How far the wheels in front turn, in radians.
const LOCK: f32 = 0.45;
/// In turns for each metre.
const KEY: f32 = 0.06;
/// Further than any kart goes in a frame. The kart was put somewhere else.
const JUMP: f32 = 3.0;

/// The shapes of a kart, worked out beside the game.
pub(super) struct Built {
    pub(super) shape: Mesh,
    /// Each one with where it goes on the kart.
    pub(super) rolling: Vec<(Rolling, Vec3, Mesh)>,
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

/// How far a kart has rolled, and where its front wheels point. Read from where it is drawn, so
/// that a replay and a race on the network need nothing more.
#[derive(Clone, Component, Debug, Default)]
pub(crate) struct Rolls {
    before: Option<Transform>,
    /// In metres.
    distance: f32,
    /// In radians, to the left.
    steer: f32,
}

impl Rolls {
    fn follow(&mut self, now: &Transform, lasted: f32) {
        /// In seconds.
        const SETTLES: f32 = 0.08;
        let Some(before) = self.before.replace(*now) else {
            return;
        };
        let moved = now.translation - before.translation;
        let ahead = moved.dot(*now.forward());
        if moved.length() > JUMP || ahead.abs() < 1e-4 {
            return;
        }
        self.distance += ahead;
        let turned = (now.rotation * before.rotation.inverse()).to_scaled_axis();
        let wanted = (BASE * turned.dot(*now.up()) / ahead)
            .atan()
            .clamp(-LOCK, LOCK);
        self.steer += (wanted - self.steer) * (1.0 - (-lasted / SETTLES).exp());
    }

    fn turn(&self, part: Rolling) -> Quat {
        let rolled = |radius: f32| Quat::from_rotation_x(-(self.distance / radius) % TAU);
        match part {
            Rolling::Front { radius } => Quat::from_rotation_y(self.steer) * rolled(radius),
            Rolling::Rear { radius } => rolled(radius),
            Rolling::Key => Quat::from_rotation_z(-(TAU * KEY * self.distance) % TAU),
        }
    }
}

pub(crate) fn roll(
    time: Res<Time>,
    mut karts: Query<(&Transform, &mut Rolls, &Children), Without<Rolling>>,
    mut parts: Query<(&Rolling, &mut Transform)>,
) {
    for (at, mut rolls, children) in &mut karts {
        rolls.follow(at, time.delta_secs());
        for child in children {
            if let Ok((part, mut transform)) = parts.get_mut(*child) {
                let rotation = rolls.turn(*part);
                let turned = transform.with_rotation(rotation);
                transform.set_if_neq(turned);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use sim::Vehicle;

    use super::*;
    use crate::settings::Look;

    const FRAME: f32 = 1.0 / 60.0;

    /// Goes around a circle for a second, to the left when `radius` is positive.
    fn around(radius: f32, speed: f32) -> Rolls {
        let mut rolls = Rolls::default();
        for n in 0..=60 {
            let turned = Quat::from_rotation_y(speed * FRAME * n as f32 / radius);
            let at = Transform::from_translation(turned * Vec3::X * radius).with_rotation(turned);
            rolls.follow(&at, FRAME);
        }
        rolls
    }

    #[test]
    fn a_wheel_rolls_forward_without_sliding() {
        let mut rolls = Rolls::default();
        rolls.follow(&Transform::default(), FRAME);
        rolls.follow(&Transform::from_xyz(0.0, 0.0, -0.4 * PI / 2.0), FRAME);
        let top = rolls.turn(Rolling::Rear { radius: 0.4 }) * Vec3::Y;
        assert!(top.distance(Vec3::NEG_Z) < 1e-3, "{top}");
    }

    #[test]
    fn the_front_wheels_point_into_the_turn() {
        for radius in [12.0, -12.0] {
            let rolls = around(radius, 15.0);
            assert!((rolls.distance - 15.0).abs() < 0.1, "{rolls:?}");
            assert!(
                (rolls.steer - (BASE / radius).atan()).abs() < 0.01,
                "{rolls:?}"
            );
        }
        assert!(around(0.8, 4.0).steer <= LOCK);
    }

    #[test]
    fn only_the_wheels_in_front_steer() {
        let shapes = Vehicle::ALL
            .iter()
            .map(|v| Built::new(Toy::of(0, *v, Look::Workshop)));
        for (rolling, at, _) in shapes.flat_map(|kart| kart.rolling) {
            let steers = matches!(rolling, Rolling::Front { .. });
            let is_wheel = !matches!(rolling, Rolling::Key);
            assert_eq!(steers, is_wheel && at.z < 0.0, "{rolling:?} at {at}");
        }
    }

    #[test]
    fn a_kart_put_somewhere_else_keeps_its_wheels() {
        let mut rolls = around(12.0, 15.0);
        let (distance, steer) = (rolls.distance, rolls.steer);
        rolls.follow(&Transform::from_xyz(50.0, 0.0, 0.0), FRAME);
        assert_eq!((rolls.distance, rolls.steer), (distance, steer));
    }
}
