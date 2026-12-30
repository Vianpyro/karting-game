//! How the body of a kart moves, and what it hits.

use glam::{Mat3, Quat, Vec2, Vec3, Vec3Swizzles};
use serde::{Deserialize, Serialize};
use track::{Barrier, Sample, Track, WayOut};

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
const WALL_REBOUND: f32 = 0.3;
/// How deep in a wall a kart may stay until the next tick, once it was pushed out of another one.
const SLIGHT: f32 = 1e-3;
/// Corners closer to a side of the silhouette than this are on it.
const SAME: f32 = 1e-4;
/// What a wall takes from the speed along it, as a share of its push.
const WALL_RUB: f32 = 0.15;
/// How fast a kart that faces a wall is turned along it, in radians per second.
const WALL_TURN: f32 = 2.5;
/// How fast a kart that is helped corrects its lean, for each second.
const LEVEL_LEAN: f32 = 6.0;
/// How quickly it stops turning otherwise, for each second.
const LEVEL_HOLD: f32 = 12.0;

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
    pub steer: f32,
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

    /// Bounces off the walls that the body met since it was at `before`, however thin they are and
    /// however fast it goes. Returns how fast it was approaching them.
    pub(crate) fn hit_barriers(
        &mut self,
        before: &Self,
        chassis: &Chassis,
        track: &Track,
    ) -> Option<f32> {
        let mut fastest = None;
        // Leaving a wall may push it into another one.
        for least in [0.0, SLIGHT, SLIGHT] {
            let (hits, speed) = self.hit_each_barrier(before, least, chassis, track);
            fastest = speed.into_iter().chain(fastest).reduce(f32::max);
            if !hits {
                return fastest;
            }
        }
        let (from, to) = (before.middle(chassis), self.middle(chassis));
        let is_across = |barrier: &Barrier| barrier.way_back(from, to).is_some();
        if track.barriers().iter().any(is_across) {
            self.position += from - to;
        }
        fastest
    }

    /// The centre of gravity, which never goes through a wall. It tells the side a kart belongs to.
    pub(crate) fn middle(&self, chassis: &Chassis) -> Vec3 {
        self.position + self.orientation * chassis.centre_of_gravity
    }

    /// Whether it was deeper than this in any, and how fast it was approaching them.
    fn hit_each_barrier(
        &mut self,
        before: &Self,
        least: f32,
        chassis: &Chassis,
        track: &Track,
    ) -> (bool, Option<f32>) {
        let from = before.middle(chassis);
        let (mut hits, mut fastest) = (false, None);
        for barrier in track.barriers() {
            if !barrier.is_beside(before.position, self.position) {
                continue;
            }
            let corners = chassis.corners.map(|corner| self.orientation * corner);
            let enters = corners.into_iter().filter_map(|arm| {
                let point = self.position + arm;
                let way = barrier.way_back(from, point);
                Some((arm, way.or_else(|| barrier.way_out(point))?))
            });
            let ends = barrier
                .ends()
                .into_iter()
                .filter_map(|end| self.meets_end(before, end, barrier.half_thickness(), chassis));
            let deepest = enters
                .chain(ends)
                .filter(|(_, way)| way.depth > least)
                .max_by(|(_, a), (_, b)| a.depth.total_cmp(&b.depth));
            let Some((arm, WayOut { normal, depth })) = deepest else {
                continue;
            };
            hits = true;
            self.position += normal * depth;
            // As high as the weight, or the wall would tip the kart.
            let centre = self.orientation * chassis.centre_of_gravity;
            let arm = arm.with_y(centre.y);
            let speed = self.speed_at(arm);
            let closing = -speed.dot(normal);
            if closing > 0.0 {
                let push = closing * (1.0 + WALL_REBOUND) / self.yields(arm, normal, chassis);
                let along = (speed + normal * closing).with_y(0.0);
                let rub = along.length().min(WALL_RUB * push);
                self.strike(
                    arm,
                    normal * push - along.normalize_or_zero() * rub,
                    chassis,
                );
                fastest = Some(closing.max(fastest.unwrap_or(0.0)));
            }
            self.turn_along(normal);
        }
        (hits, fastest)
    }

    /// The sides of the kart seen from above, however it leans, around its centre of gravity. The kart
    /// is to the left of each.
    pub(crate) fn silhouette(&self, chassis: &Chassis) -> Vec<[Vec2; 2]> {
        let points = chassis
            .corners
            .map(|corner| (self.orientation * (corner - chassis.centre_of_gravity)).xz());
        let pairs = points.iter().flat_map(|from| points.map(|to| [*from, to]));
        let is_side = |[from, to]: &[Vec2; 2]| {
            let along = (to - from).normalize_or_zero();
            along != Vec2::ZERO && points.iter().all(|at| along.perp_dot(at - from) > -SAME)
        };
        pairs.filter(is_side).collect()
    }

    /// The round end of a wall, which may come between two corners. Where it touches the sides of
    /// the kart, from its position, and the way out.
    fn meets_end(
        &self,
        before: &Self,
        end: Vec3,
        radius: f32,
        chassis: &Chassis,
    ) -> Option<(Vec3, WayOut)> {
        let middle = self.middle(chassis);
        if middle.y >= end.y {
            return None;
        }
        // Where it is from the kart, before and after.
        let [was, is] = [before.middle(chassis), middle].map(|from| (end - from).xz());
        let sides = self.silhouette(chassis).into_iter().map(|[start, stop]| {
            let along = stop - start;
            let out = -along.perp().normalize();
            (start, along, out, (was - start).dot(out))
        });
        let sides: Vec<_> = sides.collect();
        let furthest = sides.iter().fold(f32::MIN, |most, side| most.max(side.3));
        sides.into_iter().find_map(|(start, along, out, gap)| {
            let left = (is - start).dot(out);
            // It did not come from the other sides.
            if gap < furthest.min(0.0) || left >= radius {
                return None;
            }
            // Where it begins to touch this side, then where its middle goes through or stops.
            let at = |away: f32| was.lerp(is, ((gap - away) / (gap - left)).clamp(0.0, 1.0));
            let is_beside = |at: Vec2| {
                let share = (at - start).dot(along) / along.length_squared();
                (0.0..=1.0).contains(&share)
            };
            if ![radius, 0.0].map(at).into_iter().any(is_beside) {
                return None;
            }
            let flat = |at: Vec2| Vec3::new(at.x, 0.0, at.y);
            let way = WayOut {
                normal: flat(-out),
                depth: radius - left,
            };
            Some((middle - self.position + flat(is - out * left), way))
        })
    }

    pub(crate) fn up(&self) -> Vec3 {
        self.orientation * Vec3::Y
    }

    /// How it rolls and dives, without its turning to the sides.
    pub(crate) fn sway(&self) -> Vec3 {
        self.spin - self.up() * self.spin.dot(self.up())
    }

    pub(crate) fn steady(&mut self, rate: f32) {
        self.spin -= self.sway() * rate * STEP;
    }

    /// Leans towards the slope of the road.
    pub(crate) fn level_with(&mut self, road: &Sample) {
        let lean = self.up().cross(road.up());
        self.spin += (lean * LEVEL_LEAN - self.sway()) * LEVEL_HOLD * STEP;
    }

    /// Turns a kart that faces a wall towards the way it is already closest to, so that it can
    /// always drive on.
    fn turn_along(&mut self, normal: Vec3) {
        let facing = self.facing();
        let into = -facing.dot(normal);
        if into <= 0.0 {
            return;
        }
        let turn = into * WALL_TURN;
        // Counterclockwise when the wall is to the right.
        self.spin.y = if facing.cross(normal).y < 0.0 {
            self.spin.y.min(-turn)
        } else {
            self.spin.y.max(turn)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three metres up, since the height of the road must not matter.
    fn land(body: impl FnOnce(&mut Body), scrape: f32) -> (Body, Body, bool) {
        let track = crate::wheels::tests::road(0.0, |_| 3.0);
        let road = track.at(50.0);
        let mut before = Body::at_rest(&road);
        body(&mut before);
        let footing = Footing {
            track: &track,
            spot: 50.0.into(),
            road,
            is_above: true,
        };
        let values = crate::Values {
            scrape,
            ..crate::Values::default()
        };
        let mut after = before;
        let touches = after.hit_ground(CHASSIS, footing, &Tuning::new(values).unwrap());
        (before, after, touches)
    }

    const CHASSIS: &Chassis = crate::Vehicle::Clockwork.chassis();

    /// Leans on the edge of its roof, a corner first and that corner this far in the road.
    fn on_a_corner(body: &mut Body, depth: f32) -> Vec3 {
        body.orientation *= Quat::from_rotation_z(2.6) * Quat::from_rotation_x(0.3);
        let arms = CHASSIS.corners.map(|corner| body.orientation * corner);
        let lowest = arms.into_iter().min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        body.position.y -= lowest.y + depth;
        lowest
    }

    fn of_the_weight(body: &Body) -> Vec3 {
        body.speed_at(body.orientation * CHASSIS.centre_of_gravity)
    }

    fn energy(body: &Body) -> f32 {
        let spin = body.orientation.inverse() * body.spin;
        of_the_weight(body).length_squared() + (spin * spin * CHASSIS.inertia).element_sum()
    }

    fn walled() -> Track {
        let cell = r#"{ shape = "straight", right = "wall" },"#.repeat(8);
        let from = r#"{ cell = [0, 0], facing = "north" }"#;
        Track::parse(&format!(
            "theme = \"test\"\n[lap]\nfrom = {from}\npieces = [{cell}]"
        ))
        .unwrap()
    }

    /// Slides into the wall on the right with its back first, this far in it.
    fn against_the_wall(depth: f32) -> (Body, Vec3) {
        let mut body = Body::at_rest(&walled().at(80.0));
        body.orientation = Quat::from_rotation_y(0.3) * body.orientation;
        body.velocity = Vec3::new(6.0, 0.0, -15.0);
        let arms = CHASSIS.corners.map(|corner| body.orientation * corner);
        let corner = arms.into_iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
        // The road is 6.5 m wide on each side, then the verge.
        body.position.x = 8.5 + depth - corner.x;
        (body, corner)
    }

    #[test]
    fn a_wall_gives_back_some_speed_and_rubs_the_rest() {
        let (before, corner) = against_the_wall(0.1);
        let mut after = before;
        let hit = after.hit_barriers(&before, CHASSIS, &walled());
        assert!((hit.unwrap() - 6.0).abs() < 1e-3, "{hit:?}");
        let moved = after.position - before.position;
        assert!(moved.distance(Vec3::NEG_X * 0.1) < 1e-3, "{moved}");
        let centre = before.orientation * CHASSIS.centre_of_gravity;
        let arm = corner.with_y(centre.y);
        let push = 6.0 * (1.0 + WALL_REBOUND) / before.yields(arm, Vec3::NEG_X, CHASSIS);
        let gained = of_the_weight(&after) - of_the_weight(&before);
        let expected = Vec3::new(-push, 0.0, WALL_RUB * push);
        assert!(gained.distance(expected) < 1e-3, "{gained} {expected}");
        assert!(after.spin.with_y(0.0).length() < 1e-3, "{}", after.spin);
        // Nothing touches it once it is out.
        assert_eq!(after.hit_barriers(&before, CHASSIS, &walled()), None);
    }

    /// Of the sides of a kart, from left to right then from front to back.
    fn size(body: &Body) -> Vec2 {
        let sides = body.silhouette(CHASSIS);
        let ends = || sides.iter().flatten().copied();
        ends().fold(Vec2::MIN, Vec2::max) - ends().fold(Vec2::MAX, Vec2::min)
    }

    #[test]
    fn the_silhouette_of_a_kart_depends_on_how_it_leans() {
        let mut body = Body::at_rest(&walled().at(80.0));
        // The outer sides of its rear wheels, and from one axle to the other.
        assert!(size(&body).distance(Vec2::new(1.92, 1.44)) < 1e-3);
        body.orientation *= Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        // On its side, from the axles to the roof.
        assert!(
            size(&body).distance(Vec2::new(0.9, 1.44)) < 1e-3,
            "{}",
            size(&body)
        );
        for [from, to] in body.silhouette(CHASSIS) {
            assert!((to - from).perp_dot(-from) > 0.0, "the weight is inside");
        }
    }

    #[test]
    fn the_round_end_of_a_wall_is_met_by_the_side_it_comes_to() {
        let before = Body::at_rest(&walled().at(80.0));
        let mut after = before;
        after.position.z -= 1.0;
        // The front axle. The end comes 0.8 m ahead of it, a little to the right.
        let front = CHASSIS.wheels[0].at.z;
        let end = after.position + Vec3::new(0.2, 3.0, front - 0.8);
        let (arm, way) = after.meets_end(&before, end, 1.5, CHASSIS).unwrap();
        let expected = Vec3::new(0.2, CHASSIS.centre_of_gravity.y, front);
        assert!(arm.distance(expected) < 1e-3, "{arm}");
        assert!(way.normal.distance(Vec3::Z) < 1e-3 && (way.depth - 0.7).abs() < 1e-3);
        let meets = |end| after.meets_end(&before, end, 1.5, CHASSIS).is_some();
        assert!(!meets(end - Vec3::Z * 0.8), "it is too far");
        assert!(!meets(end - Vec3::Y * 2.9), "the kart is over it");
        assert!(!meets(end + Vec3::X), "a corner is closer");
    }

    #[test]
    fn a_thin_end_that_crosses_a_kart_in_one_go_leaves_by_the_side_it_came_through() {
        let before = Body::at_rest(&walled().at(80.0));
        let mut after = before;
        after.position += Vec3::new(-3.0, 0.0, -2.0);
        // Seen from the kart it goes from 1 m ahead of the front axle to 1 m behind it, and from left
        // to right.
        let front = CHASSIS.wheels[0].at.z;
        let end = before.position + Vec3::new(-1.5, 3.0, front - 1.0);
        let (_, way) = after.meets_end(&before, end, 0.025, CHASSIS).unwrap();
        assert!(way.normal.distance(Vec3::Z) < 1e-3, "{way:?}");
        assert!((way.depth - 1.025).abs() < 1e-3, "{way:?}");
    }

    #[test]
    fn a_kart_on_its_side_does_not_meet_a_wall_far_from_it() {
        let mut body = Body::at_rest(&walled().at(80.0));
        body.orientation *= Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        for way in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let end = body.position + way * 5.0 + Vec3::Y * 3.0;
            assert_eq!(body.meets_end(&body, end, 1.5, CHASSIS), None, "{way}");
        }
    }

    #[test]
    fn a_kart_that_faces_a_wall_is_turned_along_it() {
        let turned = |towards: f32, spin: f32| {
            let mut body = Body::at_rest(&walled().at(80.0));
            body.orientation = Quat::from_rotation_y(towards) * body.orientation;
            body.spin.y = spin;
            body.turn_along(Vec3::NEG_X);
            body.spin.y
        };
        // Half towards the wall, forwards then backwards.
        let half = std::f32::consts::FRAC_PI_6;
        assert!((turned(-half, 0.0) - WALL_TURN / 2.0).abs() < 1e-3);
        assert!((turned(half - std::f32::consts::PI, 0.0) + WALL_TURN / 2.0).abs() < 1e-3);
        assert_eq!(turned(-half, 4.0), 4.0);
        assert!((turned(-half, -4.0) - WALL_TURN / 2.0).abs() < 1e-3);
        assert_eq!(turned(half, 0.5), 0.5);
    }

    #[test]
    fn a_kart_that_is_helped_leans_back_to_the_road() {
        let road = walled().at(80.0);
        let mut body = Body::at_rest(&road);
        body.orientation = Quat::from_rotation_x(-0.2) * body.orientation;
        let up = body.orientation * Vec3::Y;
        // It dives, and turns to a side, which it may go on doing.
        body.spin = Vec3::X * -1.0 + up * 0.7;
        let before = body.spin;
        body.level_with(&road);
        let turning = up * before.dot(up);
        let wanted = turning + Vec3::X * 0.2_f32.sin() * LEVEL_LEAN;
        let expected = before + (wanted - before) * LEVEL_HOLD * STEP;
        assert!(
            body.spin.distance(expected) < 1e-3,
            "{} {expected}",
            body.spin
        );
        assert!(body.spin.x > before.x);
    }

    #[test]
    fn a_corner_that_lands_bounces_a_little() {
        let mut corner = Vec3::ZERO;
        let falls = |body: &mut Body| {
            corner = on_a_corner(body, 0.01);
            body.velocity = Vec3::Y * -5.0;
        };
        let (before, after, touches) = land(falls, 0.5);
        assert!(touches);
        let bounce = after.speed_at(corner).y;
        assert!((bounce - 5.0 * REBOUND).abs() < 1e-3, "{bounce}");
        // Nothing slides before, so the ground only pushes up.
        let push = of_the_weight(&after) - of_the_weight(&before);
        assert!(push.y > 1.0 && push.with_y(0.0).length() < 1e-3, "{push}");
        assert!(after.spin.length() > 1.0);
        assert!(energy(&after) < energy(&before));
        let raised = after.position - before.position;
        assert!(raised.distance(Vec3::Y * 0.01) < 1e-3, "{raised}");
    }

    #[test]
    fn a_corner_that_slides_rubs_at_most_as_hard_as_it_is_pressed() {
        for (slide, grips) in [(20.0, false), (0.5, true)] {
            let mut corner = Vec3::ZERO;
            let slides = |body: &mut Body| {
                corner = on_a_corner(body, 0.01);
                body.velocity = Vec3::new(slide, -5.0, 0.0);
            };
            let (before, after, _) = land(slides, 0.4);
            let push = of_the_weight(&after) - of_the_weight(&before);
            assert!(push.z.abs() < 1e-2, "{push}");
            let stops = slide / before.yields(corner, Vec3::X, CHASSIS);
            let rub = if grips { stops } else { 0.4 * push.y };
            assert!((push.x + rub).abs() < 1e-2, "{push} {rub}");
            assert!(energy(&after) < energy(&before));
        }
    }

    #[test]
    fn a_body_is_raised_by_its_deepest_corner_only() {
        let (before, after, touches) = land(|body| body.position.y -= 0.35, 0.5);
        assert!(touches);
        let raised = after.position - before.position;
        assert!(raised.distance(Vec3::Y * 0.1) < 2e-3, "{raised}");
        assert!(!land(|_| {}, 0.5).2);
    }

    #[test]
    fn the_side_of_the_road_pushes_a_body_out() {
        // The verge ends 7 metres from the middle, and the wheels behind reach 0.96 to the side.
        let aside = |body: &mut Body| {
            body.position += body.orientation * Vec3::new(7.0 + 0.96 - 0.35, -0.71, 0.0);
            body.velocity = body.orientation * Vec3::X * -5.0;
        };
        let (before, after, touches) = land(aside, 0.5);
        assert!(touches);
        let right = before.orientation * Vec3::X;
        let moved = after.position - before.position;
        assert!(moved.distance(right * 0.35) < 1e-2, "{moved}");
        assert!(of_the_weight(&after).dot(right) > 0.0);
    }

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
