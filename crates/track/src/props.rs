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
            let base = self.footing(at.xz(), top + LEAST);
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
