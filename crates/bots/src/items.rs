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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;

    use sim::{GridSize, Items, Tuning};
    use track::Track;

    use super::*;

    /// The first kart holds an item, and another one is this far ahead of it and aside.
    fn holding(item: Item, ahead: f32, aside: f32) -> Race {
        let house = include_str!("../../../tracks/house.toml");
        let track = Arc::new(Track::parse(house).unwrap());
        let grid = GridSize::new(2).unwrap();
        let mut race = Race::new(track, grid, Tuning::default(), Items::Out);
        let karts: Vec<_> = race.grid().karts().collect();
        race.place(karts[0], 40.0);
        race.place(karts[1], 40.0 + ahead);
        let mut snapshot = race.snapshot();
        snapshot.karts[0].bag.slot = Slot::Holding(item);
        snapshot.karts[0].motion = sim::Motion::Rolling;
        let body = &mut snapshot.karts[1].body;
        body.position += body.orientation * glam::Vec3::X * aside;
        race.restore(&snapshot).unwrap();
        race
    }

    /// What the first kart does with an item, another one being this far ahead of it.
    fn with(item: Item, ahead: f32, bend: f32) -> Option<Throw> {
        let race = holding(item, ahead, 0.0);
        let (id, kart) = race.karts().next().unwrap();
        throw(&race, id, kart, bend)
    }

    #[test]
    fn a_bot_throws_what_it_holds() {
        let race = holding(Item::Brick, 20.0, 0.0);
        let asked = crate::complete(&race, &[None, None]);
        assert_eq!([asked[0].item, asked[1].item], [Some(Throw::Forward), None]);
        let race = holding(Item::Brick, 20.0, 4.0);
        assert_eq!(crate::complete(&race, &[None, None])[0].item, None);
    }

    #[test]
    fn a_key_waits_for_a_straight() {
        assert_eq!(with(Item::Key, 100.0, 0.0), Some(Throw::Forward));
        assert_eq!(with(Item::Key, 100.0, -0.6), None);
    }

    #[test]
    fn a_brick_waits_for_someone() {
        assert_eq!(with(Item::Brick, -7.0, 0.0), Some(Throw::Backward));
        assert_eq!(with(Item::Brick, 20.0, 0.0), Some(Throw::Forward));
        assert_eq!(with(Item::Brick, 7.0, 0.0), None);
        assert_eq!(with(Item::Brick, 60.0, 0.0), None);
    }

    #[test]
    fn a_bubble_is_blown_at_once() {
        assert_eq!(with(Item::Bubble, 100.0, 1.0), Some(Throw::Forward));
    }
}
