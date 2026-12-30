//! When a bot uses what it found in a box.

use input::Throw;
use sim::{Item, Kart, KartId, Race, Slot};

/// A key is kept for a road that turns more slowly than this, in radians per second.
const STRAIGHT: f32 = 0.35;
/// How far behind a kart is when a brick dropped in front of it is hard to avoid, in metres.
const TAIL: std::ops::Range<f32> = 3.0..12.0;
/// How far ahead a kart is when a brick thrown over it lands just before it.
const LEAD: std::ops::Range<f32> = 14.0..26.0;
/// How far aside it can be.
const ASIDE: f32 = 2.0;

/// `bend` is how fast the road turns.
pub(crate) fn throw(race: &Race, id: KartId, kart: &Kart, bend: f32) -> Option<Throw> {
    let Slot::Holding(item) = kart.bag.slot else {
        return None;
    };
    let now = race.tick();
    match item {
        Item::Key => {
            let is_useful = bend.abs() < STRAIGHT && !kart.is_boosted(now);
            is_useful.then_some(Throw::Forward)
        }
        Item::Bubble => (!kart.has_bubble(now)).then_some(Throw::Forward),
        Item::Brick => {
            let me = kart.body();
            let right = me.orientation * glam::Vec3::X;
            let others = race.karts().filter(|(other, _)| *other != id);
            others.into_iter().find_map(|(_, other)| {
                let gap = other.body().position - me.position;
                if gap.dot(right).abs() > ASIDE {
                    return None;
                }
                let ahead = gap.dot(me.facing());
                if TAIL.contains(&-ahead) {
                    Some(Throw::Backward)
                } else {
                    LEAD.contains(&ahead).then_some(Throw::Forward)
                }
            })
        }
    }
}
