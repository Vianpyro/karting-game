//! How the body of a kart moves, and what it hits.

use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};
use track::Sample;

use crate::chassis::Chassis;
use crate::time::STEP;
use crate::tuning::Tuning;
use crate::wheels::{Footing, Under};

/// A kart that moves further in one tick was put back on the road.
const JUMP: f32 = 2.0;
/// A corner this close to the ground touches it.
const CLOSE: f32 = 0.02;
/// Corners higher than this above the road of the kart are far from any ground.
const FAR: f32 = 0.2;
/// Share of the speed that the ground gives back to the body.
const REBOUND: f32 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Body {
    /// Between the wheels, on the road.
    pub position: Vec3,
    pub velocity: Vec3,
    /// From a kart that faces -Z, with Y up.
    pub orientation: Quat,
    /// Around each axis of the world, in radians per second.
    pub spin: Vec3,
    /// What the driver turned the wheels in front by, in radians to the right.
    pub(crate) steer: f32,
}

impl Body {
    pub(crate) fn at_rest(spot: &Sample) -> Self {
        let axes = Mat3::from_cols(spot.right, spot.up(), -spot.forward);
        Self {
            position: spot.position,
            velocity: Vec3::ZERO,
            orientation: Quat::from_mat3(&axes).normalize(),
            spin: Vec3::ZERO,
            steer: 0.0,
        }
    }

    pub fn forward(&self) -> Vec3 {
        self.orientation * Vec3::NEG_Z
    }

    /// Clockwise seen from above, from -Z.
    pub fn heading(&self) -> f32 {
        let forward = self.forward();
        forward.x.atan2(-forward.z)
    }

    /// Ahead, seen from above.
    pub fn facing(&self) -> Vec3 {
        let heading = self.heading();
        Vec3::new(heading.sin(), 0.0, -heading.cos())
    }

    pub fn speed(&self) -> f32 {
        self.velocity.dot(self.forward())
    }

    /// How fast it slides to its right.
    pub(crate) fn skid(&self) -> f32 {
        self.velocity.dot(self.orientation * Vec3::X)
    }

    /// `t` goes from 0, this body, to 1, the one a tick later. A kart that was put back on the road
    /// does not cross the space in between.
    pub fn towards(&self, later: &Self, t: f32) -> Self {
        let mut body = *later;
        if self.position.distance(later.position) < JUMP {
            body.position = self.position.lerp(later.position, t);
            body.velocity = self.velocity.lerp(later.velocity, t);
            body.orientation = self.orientation.slerp(later.orientation, t);
        }
        body
    }
}

impl Body {
    /// Moves freely for a tick under these forces.
    pub(crate) fn move_by(&mut self, total: Vec3, twist: Vec3, chassis: &Chassis) {
        let centre = self.orientation * chassis.centre_of_gravity;
        let velocity = self.speed_at(centre) + total * STEP;
        let middle = self.position + centre + velocity * STEP;
        self.spin += twist * STEP;
        let turned = Quat::from_scaled_axis(self.spin * STEP) * self.orientation;
        self.orientation = turned.normalize();
        let centre = self.orientation * chassis.centre_of_gravity;
        self.position = middle - centre;
        self.velocity = velocity - self.spin.cross(centre);
    }

    /// Of a point of the body, from its position.
    pub(crate) fn speed_at(&self, arm: Vec3) -> Vec3 {
        self.velocity + self.spin.cross(arm)
    }

    /// What a moment around the centre of gravity adds to the spin.
    pub(crate) fn turned_by(&self, moment: Vec3, chassis: &Chassis) -> Vec3 {
        let local = self.orientation.inverse() * moment;
        self.orientation * (local / chassis.inertia)
    }

    /// How much speed a push of 1 along a direction gives to the point that receives it.
    pub(crate) fn yields(&self, arm: Vec3, along: Vec3, chassis: &Chassis) -> f32 {
        let lever = arm - self.orientation * chassis.centre_of_gravity;
        let spin = self.turned_by(lever.cross(along), chassis);
        1.0 + spin.cross(lever).dot(along)
    }

    /// Receives a push at a point, all at once.
    pub(crate) fn strike(&mut self, arm: Vec3, push: Vec3, chassis: &Chassis) {
        let centre = self.orientation * chassis.centre_of_gravity;
        let velocity = self.speed_at(centre) + push;
        self.spin += self.turned_by((arm - centre).cross(push), chassis);
        self.velocity = velocity - self.spin.cross(centre);
    }

    /// Stops the body where it enters the ground. Whether it touches it.
    pub(crate) fn hit_ground(
        &mut self,
        chassis: &Chassis,
        footing: Footing,
        tuning: &Tuning,
    ) -> bool {
        let up = footing.road.up();
        let (mut touches, mut out) = (false, Vec3::ZERO);
        for corner in chassis.corners {
            let arm = self.orientation * corner;
            let point = self.position + arm;
            if (point - footing.road.position).dot(up) > FAR {
                continue;
            }
            let (normal, depth) = match footing.under(point) {
                Some(Under::Surface { normal, height, .. }) if height <= CLOSE => (normal, -height),
                Some(Under::Behind { normal, depth }) => (normal, depth),
                _ => continue,
            };
            touches = true;
            // As far as the deepest corner along each direction.
            out += normal * (depth - out.dot(normal)).max(0.0);
            let speed = self.speed_at(arm);
            let closing = -speed.dot(normal);
            if closing <= 0.0 {
                continue;
            }
            let push = closing * (1.0 + REBOUND) / self.yields(arm, normal, chassis);
            let slide = speed + normal * closing;
            let along = slide.normalize_or_zero();
            let rub = (slide.length() / self.yields(arm, along, chassis)).min(tuning.scrape * push);
            self.strike(arm, normal * push - along * rub, chassis);
        }
        self.position += out;
        touches
    }
}

#[cfg(test)]
mod tests {
    use track::Track;

    use super::*;

    #[test]
    fn a_body_moves_between_two_ticks_but_not_across_a_return() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let from = Body::at_rest(&track.at(0.0));
        let near = Body {
            position: from.position + Vec3::X,
            velocity: Vec3::Z * 4.0,
            orientation: Quat::from_rotation_y(-1.0) * from.orientation,
            ..from
        };
        let between = from.towards(&near, 0.25);
        assert!(between.position.distance(from.position + Vec3::X * 0.25) < 1e-4);
        assert_eq!(between.velocity, Vec3::Z);
        assert!((between.heading() - from.heading() - 0.25).abs() < 1e-5);
        for far in [2.0, 3.0] {
            let far = Body {
                position: from.position + Vec3::Y * far,
                ..near
            };
            assert_eq!(from.towards(&far, 0.25), far);
        }
    }
}
