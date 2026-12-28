//! What karts do to each other.

use glam::Vec3;

use crate::chassis::{BALLS, Chassis};
use crate::event::Event;
use crate::kart::Kart;
use crate::race::KartId;
use crate::time::Tick;
use crate::tuning::KART_RADIUS;

/// Karts that meet slower than this do not throw each other over, in metres per second.
const ROUGH: f32 = 10.0;

/// Where two karts touch.
struct Touch {
    /// From the first kart to the second.
    normal: Vec3,
    overlap: f32,
    at: Vec3,
}

fn touch(a: &Kart, b: &Kart) -> Option<Touch> {
    let ball = |kart: &Kart, at: Vec3| kart.body.position + kart.body.orientation * at;
    let (mut total, mut normal, mut at, mut deepest) = (0.0, Vec3::ZERO, Vec3::ZERO, 0.0_f32);
    for first in BALLS {
        for second in BALLS {
            let (from, to) = (ball(a, first), ball(b, second));
            let overlap = 2.0 * KART_RADIUS - from.distance(to);
            if overlap > 0.0 {
                total += overlap;
                normal += (to - from).normalize_or(Vec3::X) * overlap;
                at += from.midpoint(to) * overlap;
                deepest = deepest.max(overlap);
            }
        }
    }
    (total > 0.0).then(|| Touch {
        normal: normal.normalize_or(Vec3::X),
        overlap: deepest,
        at: at / total,
    })
}

/// Pushes a kart at a point. One that is protected does not turn.
fn push(kart: &mut Kart, at: Vec3, by: Vec3, now: Tick) {
    if kart.protection_left(now).is_some() {
        kart.body.velocity += by;
    } else {
        let arm = at - kart.body.position;
        kart.body.strike(arm, by, &Chassis::COMMON);
    }
}

/// How fast a kart goes there, and how much a push along `normal` changes it.
fn meets(kart: &Kart, at: Vec3, normal: Vec3, now: Tick) -> (Vec3, f32) {
    if kart.protection_left(now).is_some() {
        return (kart.body.velocity, 1.0);
    }
    let arm = at - kart.body.position;
    let yields = kart.body.yields(arm, normal, &Chassis::COMMON);
    (kart.body.speed_at(arm), yields)
}

/// Every kart weighs the same.
pub(crate) fn collide(karts: &mut [Kart], bounce: f32, now: Tick, events: &mut Vec<Event>) {
    /// Between the middles of two karts that touch.
    const FURTHEST: f32 = 2.0 * (KART_RADIUS + 0.65);
    for second in 1..karts.len() {
        let (before, rest) = karts.split_at_mut(second);
        let b = &mut rest[0];
        for (first, a) in before.iter_mut().enumerate().filter(|(_, a)| a.is_solid()) {
            let between = a.body.position.distance_squared(b.body.position);
            if !b.is_solid() || between > FURTHEST * FURTHEST {
                continue;
            }
            let Some(Touch {
                normal,
                overlap,
                at,
            }) = touch(a, b)
            else {
                continue;
            };
            a.body.position -= normal * overlap / 2.0;
            b.body.position += normal * overlap / 2.0;
            let [(speed_a, yields_a), (speed_b, yields_b)] =
                [&*a, &*b].map(|kart| meets(kart, at, normal, now));
            let closing = (speed_a - speed_b).dot(normal).max(0.0);
            let by = normal * closing * (1.0 + bounce) / (yields_a + yields_b);
            push(a, at, -by, now);
            push(b, at, by, now);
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

    /// Two karts whose centres are `between` apart, closing at 10 m/s.
    fn contact(between: Vec3) -> [Kart; 2] {
        contact_in(between, [Motion::Rolling; 2])
    }

    fn contact_in(between: Vec3, motions: [Motion; 2]) -> [Kart; 2] {
        let source = include_str!("../../../tracks/house.toml");
        let track = Track::parse(source).unwrap();
        let mut karts = [Kart::on_grid(&track.grid()[0], &track); 2];
        karts[1].body.position += between;
        karts[0].body.velocity = Vec3::X * 7.0;
        karts[1].body.velocity = Vec3::X * -3.0;
        karts[0].motion = motions[0];
        karts[1].motion = motions[1];
        collide(&mut karts, 0.5, Tick(1), &mut Vec::new());
        karts
    }

    #[test]
    fn a_contact_separates_and_bounces() {
        let [a, b] = contact(Vec3::X);
        assert!(touch(&a, &b).is_none_or(|touch| touch.overlap < 1e-3));
        let middle = (a.body.position + b.body.position) / 2.0;
        let start = contact(Vec3::X * 5.0)[0].body.position;
        assert!(middle.distance(start + Vec3::X * 0.5) < 1e-3);

        // Side by side, they hardly turn.
        let of_the_weight = |kart: &Kart| {
            let centre = kart.body.orientation * Chassis::COMMON.centre_of_gravity;
            kart.body.speed_at(centre)
        };
        let [a, b] = [a, b].map(|kart| of_the_weight(&kart));
        assert!((a + b).distance(Vec3::X * 4.0) < 1e-3, "{a} {b}");
        assert!((3.0..5.5).contains(&(b - a).x), "{a} {b}");
    }

    #[test]
    fn a_contact_at_the_back_turns_both_karts() {
        let [a, b] = contact(Vec3::new(1.0, 0.0, 1.5));
        assert!(a.body.spin.y.abs() > 1.0 && b.body.spin.y.abs() > 1.0);
        assert!(a.body.spin.y * b.body.spin.y > 0.0);
    }

    #[test]
    fn karts_side_by_side_or_moving_apart_keep_their_speed() {
        for between in [Vec3::X * 1.7, Vec3::NEG_X, Vec3::Z * 2.5] {
            let [a, b] = contact(between);
            assert_eq!(a.body.velocity, Vec3::X * 7.0);
            assert_eq!(b.body.velocity, Vec3::X * -3.0);
        }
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
