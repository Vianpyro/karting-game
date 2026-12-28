//! What karts do to each other.

use glam::Vec3;

use crate::chassis::{Ball, Chassis, WHEELS};
use crate::event::Event;
use crate::kart::Kart;
use crate::race::KartId;
use crate::time::Tick;
use crate::vehicle::Vehicle;

/// Karts that meet slower than this do not throw each other over, in metres per second.
const ROUGH: f32 = 10.0;

/// Where two karts touch.
struct Touch {
    /// From the first kart to the second.
    normal: Vec3,
    overlap: f32,
    at: Vec3,
}

/// The balls of a kart where they are in the world.
fn placed(kart: &Kart, chassis: &Chassis) -> [Ball; 2 + WHEELS] {
    chassis.balls().map(|ball| Ball {
        at: kart.body.position + kart.body.orientation * ball.at,
        ..ball
    })
}

fn touch(a: &[Ball], b: &[Ball]) -> Option<Touch> {
    /// Steeper than this, one kart is on top of the other.
    const ON_TOP: f32 = 0.7;
    let (mut total, mut normal, mut at, mut deepest) = (0.0, Vec3::ZERO, Vec3::ZERO, 0.0_f32);
    for first in a {
        for second in b {
            let (from, to) = (first.at, second.at);
            let overlap = first.radius + second.radius - from.distance(to);
            if overlap > 0.0 {
                total += overlap;
                normal += (to - from).normalize_or(Vec3::X) * overlap;
                at += from.midpoint(to) * overlap;
                deepest = deepest.max(overlap);
            }
        }
    }
    let normal = normal.normalize_or(Vec3::X);
    // Wheels of two sizes would lift each other, and roll karts over that only rub.
    let normal = if normal.y.abs() < ON_TOP {
        normal.with_y(0.0).normalize()
    } else {
        normal
    };
    (total > 0.0).then(|| Touch {
        normal,
        overlap: deepest,
        at: at / total,
    })
}

/// Pushes a kart at a point. One that is protected does not turn.
fn push(kart: &mut Kart, chassis: &Chassis, at: Vec3, by: Vec3, now: Tick) {
    if kart.protection_left(now).is_some() {
        kart.body.velocity += by;
    } else {
        let arm = at - kart.body.position;
        kart.body.strike(arm, by, chassis);
    }
}

/// How fast a kart goes there, and how much a push along `normal` changes it.
fn meets(kart: &Kart, chassis: &Chassis, at: Vec3, normal: Vec3, now: Tick) -> (Vec3, f32) {
    if kart.protection_left(now).is_some() {
        return (kart.body.velocity, 1.0);
    }
    let arm = at - kart.body.position;
    let yields = kart.body.yields(arm, normal, chassis);
    (kart.body.speed_at(arm), yields)
}

/// The heavier of two karts moves less.
pub(crate) fn collide(
    karts: &mut [Kart],
    vehicle: impl Fn(KartId) -> Vehicle,
    bounce: f32,
    now: Tick,
    events: &mut Vec<Event>,
) {
    /// Between the middles of two karts that touch.
    const FURTHEST: f32 = 3.1;
    for second in 1..karts.len() {
        let (before, rest) = karts.split_at_mut(second);
        let b = &mut rest[0];
        for (first, a) in before.iter_mut().enumerate().filter(|(_, a)| a.is_solid()) {
            let between = a.body.position.distance_squared(b.body.position);
            if !b.is_solid() || between > FURTHEST * FURTHEST {
                continue;
            }
            let (vehicle_a, vehicle_b) = (vehicle(KartId(first)), vehicle(KartId(second)));
            let (of_a, of_b) = (vehicle_a.chassis(), vehicle_b.chassis());
            let light = |vehicle: Vehicle| 1.0 / vehicle.character().weight();
            let (light_a, light_b) = (light(vehicle_a), light(vehicle_b));
            let Some(Touch {
                normal,
                overlap,
                at,
            }) = touch(&placed(a, of_a), &placed(b, of_b))
            else {
                continue;
            };
            let apart = normal * overlap / (light_a + light_b);
            a.body.position -= apart * light_a;
            b.body.position += apart * light_b;
            let (speed_a, yields_a) = meets(a, of_a, at, normal, now);
            let (speed_b, yields_b) = meets(b, of_b, at, normal, now);
            let closing = (speed_a - speed_b).dot(normal).max(0.0);
            let by = normal * closing * (1.0 + bounce) / (yields_a * light_a + yields_b * light_b);
            push(a, of_a, at, -by * light_a, now);
            push(b, of_b, at, by * light_b, now);
            if closing < ROUGH {
                a.settle();
                b.settle();
            }
            events.push(Event::Contact {
                karts: [KartId(first), KartId(second)],
                normal,
                speed: closing,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use track::Track;

    use super::*;
    use crate::kart::Motion;

    const CLOCKWORK: &Chassis = Vehicle::Clockwork.chassis();

    /// Two karts whose centres are `between` apart, closing at 10 m/s.
    fn contact(between: Vec3) -> [Kart; 2] {
        contact_in(between, [Motion::Rolling; 2])
    }

    fn contact_in(between: Vec3, motions: [Motion; 2]) -> [Kart; 2] {
        contact_of([Vehicle::Clockwork; 2], between, motions)
    }

    fn contact_of(vehicles: [Vehicle; 2], between: Vec3, motions: [Motion; 2]) -> [Kart; 2] {
        let source = include_str!("../../../tracks/house.toml");
        let track = Track::parse(source).unwrap();
        let mut karts = [Kart::on_grid(&track.grid()[0], &track); 2];
        karts[1].body.position += between;
        karts[0].body.velocity = Vec3::X * 7.0;
        karts[1].body.velocity = Vec3::X * -3.0;
        karts[0].motion = motions[0];
        karts[1].motion = motions[1];
        let vehicle = |id: KartId| vehicles[id.0];
        collide(&mut karts, vehicle, 0.5, Tick(1), &mut Vec::new());
        karts
    }

    #[test]
    fn a_contact_separates_and_bounces() {
        let [a, b] = contact(Vec3::X * 1.7);
        assert!(
            touch(&placed(&a, CLOCKWORK), &placed(&b, CLOCKWORK))
                .is_none_or(|touch| touch.overlap < 1e-3)
        );
        let middle = (a.body.position + b.body.position) / 2.0;
        let start = contact(Vec3::X * 5.0)[0].body.position;
        assert!(middle.distance(start + Vec3::X * 0.85) < 1e-3);

        let of_the_weight = |kart: &Kart| {
            let centre = kart.body.orientation * CLOCKWORK.centre_of_gravity;
            kart.body.speed_at(centre)
        };
        let [a, b] = [a, b].map(|kart| of_the_weight(&kart));
        assert!((a + b).distance(Vec3::X * 4.0) < 1e-3, "{a} {b}");
        assert!(b.x > a.x, "{a} {b}");
    }

    #[test]
    fn karts_that_touch_part_by_as_much_as_they_overlap() {
        for vehicles in [
            [Vehicle::Clockwork; 2],
            [Vehicle::Tractor, Vehicle::Soapbox],
            [Vehicle::Soapbox, Vehicle::Racer],
        ] {
            // Far apart, neither moves.
            let still = contact_of(vehicles, Vec3::X * 5.0, [Motion::Rolling; 2]);
            let mut before = still;
            before[1].body.position -= Vec3::X * 3.4;
            let after = contact_of(vehicles, Vec3::X * 1.6, [Motion::Rolling; 2]);

            let [a, b] = [0, 1].map(|n| placed(&before[n], vehicles[n].chassis()));
            let Touch {
                normal,
                overlap,
                at,
            } = touch(&a, &b).unwrap();
            let moved =
                [0, 1].map(|n| (after[n].body.position - before[n].body.position).dot(normal));
            assert!((moved[1] - moved[0] - overlap).abs() < 1e-3, "{moved:?}");
            let weights = vehicles.map(|vehicle| vehicle.character().weight());
            assert!((moved[0] * weights[0] + moved[1] * weights[1]).abs() < 1e-3);

            // They meet at 10 m/s, and half of it is given back where they touch.
            let [a, b] = after.map(|kart| kart.body.speed_at(at - kart.body.position).dot(normal));
            assert!(
                (b - a - 5.0 * normal.x).abs() < 1e-3,
                "{vehicles:?} {a} {b}"
            );
        }
    }

    #[test]
    fn the_deepest_of_two_touches_counts_most() {
        let ball = |x, z| Ball {
            at: Vec3::new(x, 0.0, z),
            radius: 1.0,
        };
        let found = touch(&[ball(0.0, 0.0)], &[ball(1.0, 0.0), ball(0.0, 1.9)]).unwrap();
        assert!(found.normal.distance(Vec3::new(1.0, 0.0, 0.1).normalize()) < 1e-3);
        assert_eq!(found.overlap, 1.0);
    }

    #[test]
    fn karts_that_lean_towards_each_other_touch_from_further() {
        let source = include_str!("../../../tracks/house.toml");
        let track = Track::parse(source).unwrap();
        let mut karts = [Kart::on_grid(&track.grid()[0], &track); 2];
        karts[1].body.position += Vec3::X * 2.55;
        for (kart, side) in karts.iter_mut().zip([-1.0, 1.0]) {
            kart.motion = Motion::Rolling;
            kart.body.orientation = glam::Quat::from_rotation_z(side * 1.57);
        }
        let mut events = Vec::new();
        let clockwork = |_| Vehicle::Clockwork;
        collide(&mut karts, clockwork, 0.5, Tick(1), &mut events);
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn a_heavy_kart_moves_a_light_one_more_than_itself() {
        let vehicles = [Vehicle::Tractor, Vehicle::Soapbox];
        let [heavy, light] = contact_of(vehicles, Vec3::X * 1.7, [Motion::Rolling; 2]);
        let [lost, gained] = [(&heavy, 7.0), (&light, -3.0)].map(|(kart, before)| {
            let vehicle = if before > 0.0 {
                vehicles[0]
            } else {
                vehicles[1]
            };
            let centre = kart.body.orientation * vehicle.chassis().centre_of_gravity;
            kart.body.speed_at(centre).x - before
        });
        let weights = vehicles.map(|vehicle| vehicle.character().weight());
        assert!((lost * weights[0] + gained * weights[1]).abs() < 1e-3);
        assert!(gained > -1.5 * lost && lost < 0.0, "{lost} {gained}");
    }

    #[test]
    fn a_contact_at_the_back_turns_both_karts() {
        let [a, b] = contact(Vec3::new(1.5, 0.0, 1.5));
        assert!(a.body.spin.y.abs() > 1.0 && b.body.spin.y.abs() > 1.0);
        assert!(a.body.spin.y * b.body.spin.y > 0.0);
    }

    #[test]
    fn karts_side_by_side_or_moving_apart_keep_their_speed() {
        for between in [Vec3::X * 2.0, Vec3::NEG_X, Vec3::Z * 2.5] {
            let [a, b] = contact(between);
            assert_eq!(a.body.velocity, Vec3::X * 7.0);
            assert_eq!(b.body.velocity, Vec3::X * -3.0);
        }
    }

    #[test]
    fn karts_side_by_side_do_not_lift_each_other() {
        let on = |vehicle: Vehicle, at| {
            let source = include_str!("../../../tracks/house.toml");
            let track = Track::parse(source).unwrap();
            let mut kart = Kart::on_grid(&track.grid()[0], &track);
            kart.body.position = at;
            placed(&kart, vehicle.chassis())
        };
        let soapbox = on(Vehicle::Soapbox, Vec3::ZERO);
        let beside = on(Vehicle::Tractor, Vec3::new(1.7, 0.0, 0.2));
        assert_eq!(touch(&soapbox, &beside).unwrap().normal.y, 0.0);
        let above = on(Vehicle::Tractor, Vec3::Y * 1.4);
        assert!(touch(&soapbox, &above).unwrap().normal.y > 0.9);
    }

    #[test]
    fn karts_at_the_same_point_are_separated() {
        let [a, b] = contact(Vec3::ZERO);
        assert!(b.body.position.x - a.body.position.x > 1.59);
    }

    #[test]
    fn a_returning_kart_cannot_be_hit() {
        let away = Motion::Respawning {
            until: Tick::default(),
        };
        for motions in [[away, Motion::Rolling], [Motion::Rolling, away]] {
            let [a, b] = contact_in(Vec3::X, motions);
            assert_eq!(b.body.position - a.body.position, Vec3::X);
            assert_eq!(a.body.velocity, Vec3::X * 7.0);
        }
    }
}
