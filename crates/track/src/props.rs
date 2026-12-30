//! What holds the roads up: piles of what was at hand, on the floor or on the furniture.

use glam::{Vec2, Vec3, Vec3Swizzles};
use serde::Deserialize;

use crate::SLAB;
use crate::decor::{COARSE, Lots, Room, around};
use crate::fork::Fork;
use crate::track::{SPACING, Track, Way};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PropKind {
    Books,
    Cubes,
    Cartons,
    /// Boxes of board games.
    Games,
}

/// A pile that reaches the bottom of a road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prop {
    pub kind: PropKind,
    pub foot: Vec3,
    pub height: f32,
    /// In degrees.
    pub turn: f32,
    /// From its middle to its sides.
    pub half: Vec2,
    /// Tells it from the others.
    pub seed: u64,
}

/// Between two piles, in metres.
const GAPS: [f32; 2] = [9.0, 17.0];
/// A road this close to something lies on it.
const LEAST: f32 = 0.4;

impl PropKind {
    pub const ALL: [Self; 4] = [Self::Books, Self::Cubes, Self::Cartons, Self::Games];

    fn half(self) -> Vec2 {
        match self {
            Self::Books => Vec2::new(4.6, 3.2),
            Self::Cubes => Vec2::new(2.2, 2.2),
            Self::Cartons => Vec2::new(5.4, 3.6),
            Self::Games => Vec2::new(5.4, 3.6),
        }
    }
}

impl Track {
    pub fn props(&self) -> &[Prop] {
        &self.props
    }

    /// Comes last, since piles are only put where there is room.
    pub(crate) fn prop(&mut self, way: Way, kinds: &[PropKind]) {
        let mut lots = Lots(match way {
            Way::Lap => 1,
            Way::Fork(fork) => 2 + u64::from(fork),
        });
        let mut metres = 0.0;
        while let Some(kind) = lots.pick(kinds) {
            metres += GAPS[0] + (GAPS[1] - GAPS[0]) * lots.share();
            let seed = lots.draw();
            let (aside, turn) = (lots.share() - 0.5, lots.share() - 0.5);
            let length = self.fork(way).map_or(self.length(), Fork::length);
            if length <= metres {
                break;
            }
            let Some(road) = self.paved(way, metres) else {
                continue;
            };
            let half = kind.half();
            let at = road.across(3.0 * aside);
            let ahead =
                Vec2::from_angle(0.5 * turn).rotate(road.forward.xz().normalize_or(Vec2::Y));
            // The lowest place of the road over it, which may lean and climb.
            let drop = half.x * road.right.y.abs() + half.y * road.forward.y.abs();
            let top = at.y - drop - SLAB;
            let base = self.footing(at.xz(), top);
            let height = top - base;
            if height < LEAST {
                continue;
            }
            let room = Room {
                at: at.xz(),
                ahead,
                half,
                heights: [base, top],
            };
            let is_taken = self.treads().any(|tread| tread.room().meets(&room))
                || self.objects.iter().any(|object| object.room().meets(&room))
                || self.props.iter().any(|prop| prop.room().meets(&room))
                || self.is_on_other_road(&room, way, metres);
            if !is_taken {
                self.props.push(Prop {
                    kind,
                    foot: at.with_y(base),
                    height,
                    turn: ahead.angle_to(Vec2::Y).to_degrees().rem_euclid(360.0),
                    half,
                    seed,
                });
            }
        }
    }
}

impl Track {
    /// Whether a pile stands in another road, or in a further part of the one it holds.
    fn is_on_other_road(&self, room: &Room, way: Way, metres: f32) -> bool {
        const OWN: f32 = 15.0;
        let forks = (0..).map(Way::Fork).zip(self.forks());
        let mut roads = std::iter::once((Way::Lap, self.samples())).chain(forks);
        roads.any(|(other, road)| {
            road.iter().enumerate().step_by(COARSE).any(|(i, s)| {
                let is_own = other == way && (i as f32 * SPACING - metres).abs() < OWN;
                !is_own && room.is_near(s) && room.meets(&around(s))
            })
        })
    }
}

impl Prop {
    pub(crate) fn room(&self) -> Room {
        Room {
            at: self.foot.xz(),
            ahead: Vec2::from_angle(-self.turn.to_radians()).rotate(Vec2::Y),
            half: self.half,
            heights: [self.foot.y, self.foot.y + self.height],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_of_a_pile_is_where_it_is_drawn() {
        let prop = Prop {
            kind: PropKind::Books,
            foot: Vec3::new(3.0, -2.0, 5.0),
            height: 6.0,
            turn: 30.0,
            half: PropKind::Books.half(),
            seed: 1,
        };
        let room = prop.room();
        assert_eq!((room.at, room.half), (Vec2::new(3.0, 5.0), prop.half));
        assert_eq!(room.heights, [-2.0, 4.0]);
        // Its front turns from the south towards the east.
        assert!(room.ahead.distance(Vec2::new(0.5, 0.75_f32.sqrt())) < 1e-4);
    }

    #[test]
    fn a_pile_stands_in_no_road_and_in_nothing_else() {
        for source in [
            include_str!("../../../tracks/house.toml"),
            include_str!("../../../tracks/coaster.toml"),
            include_str!("../../../tracks/stairs.toml"),
        ] {
            let track = Track::parse(source).unwrap();
            assert!(track.props().len() > 30);
            let roads = || [track.samples()].into_iter().chain(track.forks()).flatten();
            for (i, prop) in track.props().iter().enumerate() {
                let room = prop.room();
                let is_through = |s: &crate::Sample| {
                    let surface = Room {
                        heights: [s.position.y, s.position.y + 0.1],
                        ..around(s)
                    };
                    s.position.y < room.heights[1] - 1.0 && room.meets(&surface)
                };
                assert!(!roads().any(is_through), "{prop:?}");
                let others = track.props()[..i].iter().map(Prop::room);
                let objects = track.objects().iter().map(crate::Object::room);
                let treads = track.treads().map(|tread| tread.room());
                assert!(
                    !others
                        .chain(objects)
                        .chain(treads)
                        .any(|other| other.meets(&room)),
                    "{prop:?}"
                );
            }
        }
    }

    #[test]
    fn a_bridge_has_no_pile_in_the_road_below() {
        let straights = |rise: &str| vec![format!("{{ shape = \"straight\"{rise} }}"); 4];
        let bend = || vec!["{ shape = { turn = { to = \"right\", size = 2 } } }".to_owned(); 2];
        // Once around, 8 m higher, then over its own start.
        let climb = straights(", rise = 1");
        let pieces = [straights(""), bend(), climb, bend(), straights("")].concat();
        let track = Track::parse(&format!(
            "theme = \"test\"\n[lap]\nfrom = {{ cell = [0, 0], facing = \"north\" }}\n\
             held_by = [\"cubes\"]\npieces = [{}]",
            pieces.join(", ")
        ));
        let track = track.unwrap();
        let is_there =
            |prop: &&Prop| prop.foot.x.abs() < 5.0 && (-65.0..5.0).contains(&prop.foot.z);
        let heights: Vec<_> = (track.props().iter().filter(is_there))
            .map(|prop| prop.height)
            .collect();
        assert!(
            heights.len() > 2 && heights.iter().all(|height| *height < 7.0),
            "{:?}",
            track.props()
        );
        // Those of the climb are still there.
        assert!(track.props().iter().any(|prop| prop.height > 9.0));
    }

    #[test]
    fn a_road_that_nearly_lies_on_a_table_needs_no_pile_there() {
        let pieces = ["{ shape = \"straight\" }"; 9].join(", ");
        // The bottom of the road is 10.4 m above the floor.
        let on_the_table = |size: f32| {
            let track = Track::parse(&format!(
                "theme = \"test\"\n[lap]\nfrom = {{ cell = [0, 0], level = 2, facing = \"north\" }}\n\
                 held_by = [\"cubes\"]\npieces = [{pieces}]\n\
                 [[objects]]\nkind = \"table\"\npaint = \"red\"\nat = [[0, -60, 0, {size}]]"
            ));
            let track = track.unwrap();
            let is_there = |prop: &&Prop| (prop.foot.z + 60.0).abs() < 25.0;
            let there = track.props().iter().filter(is_there);
            there.map(|prop| prop.height).collect::<Vec<_>>()
        };
        assert_eq!(on_the_table(10.2), []);
        let high = on_the_table(9.0);
        assert!(high.len() > 1 && high.iter().all(|height| (height - 1.4).abs() < 1e-3));
    }
}
