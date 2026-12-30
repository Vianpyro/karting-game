//! What dresses a track: toys and furniture, and paint. None of it touches a kart.
//!
//! A kart is a toy of 6 cm, so a metre here is 3 cm of the house.

use std::ops::RangeInclusive;

use glam::{Vec2, Vec3, Vec3Swizzles};
use serde::Deserialize;

use crate::interior::Interior;
use crate::track::{Sample, Track, TrackError, Way};
use crate::{FLOOR, HEADROOM, SLAB, TUNNEL_SIDE, VERGE};

pub(crate) const MOST_OBJECTS: usize = 800;
const MOST_STROKES: usize = 200;
/// Of all the strokes together, in metres, since each one is cut in small pieces to be drawn.
const MOST_PAINT: f32 = 10_000.0;
/// The furthest roads end 1000 m from the first cell.
const FURTHEST: RangeInclusive<f32> = -1_200.0..=1_200.0;
const SIZES: RangeInclusive<f32> = 0.3..=90.0;
const WIDTHS: RangeInclusive<f32> = 0.2..=12.0;
/// Samples between two that are checked against a toy.
pub(crate) const COARSE: usize = 4;
/// From one of them to a little more than half way to the next.
const STRIDE: f32 = 1.2;

/// The colours of the house. What each one looks like depends on the light.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Paint {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Plum,
    Cream,
}

impl Paint {
    pub const ALL: [Self; 8] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Plum,
        Self::Cream,
    ];

    /// Goes around the palette.
    #[must_use]
    pub fn next(self, steps: usize) -> Self {
        Self::ALL[(self as usize + steps) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectKind {
    Cube,
    /// Three cubes on top of each other.
    Tower,
    /// With its point up.
    Pencil,
    /// A pile of them.
    Books,
    Cup,
    /// On its edge.
    Button,
    /// Of cotton.
    Reel,
    Ball,
    Plate,
    /// Of cereals.
    Packet,
    /// Closed with tape.
    Carton,
    /// A carton that was opened.
    Crate,
    /// A rolled up carpet.
    Roll,
    /// With a picture in it.
    Frame,
    Plant,
    Lamp,
    Table,
    Sofa,
    /// With books in it.
    Shelf,
    Desk,
    Chair,
    Bed,
    Wardrobe,
    Pillow,
    /// For toys.
    Chest,
    /// Of a funfair, like the last two.
    Stall,
    Wheel,
    Carousel,
    /// Of rubber.
    Boot,
    Umbrella,
    Plank,
}

/// What a kind is like when it is one metre high.
struct Traits {
    /// Of the box around it, from its middle to each side.
    half: Vec2,
    /// Of what can carry something, on its top.
    top: Option<Vec2>,
    /// Heights in a house, in metres of the game.
    sizes: RangeInclusive<f32>,
}

impl ObjectKind {
    pub const ALL: [Self; 31] = [
        Self::Cube,
        Self::Tower,
        Self::Pencil,
        Self::Books,
        Self::Cup,
        Self::Button,
        Self::Reel,
        Self::Ball,
        Self::Plate,
        Self::Packet,
        Self::Carton,
        Self::Crate,
        Self::Roll,
        Self::Frame,
        Self::Plant,
        Self::Lamp,
        Self::Table,
        Self::Sofa,
        Self::Shelf,
        Self::Desk,
        Self::Chair,
        Self::Bed,
        Self::Wardrobe,
        Self::Pillow,
        Self::Chest,
        Self::Stall,
        Self::Wheel,
        Self::Carousel,
        Self::Boot,
        Self::Umbrella,
        Self::Plank,
    ];

    fn traits(self) -> Traits {
        let traits = |half: [f32; 2], top: Option<[f32; 2]>, sizes| Traits {
            half: half.into(),
            top: top.map(Vec2::from),
            sizes,
        };
        match self {
            Self::Cube => traits([0.5, 0.5], Some([0.5, 0.5]), 2.0..=4.0),
            Self::Tower => traits([0.25, 0.25], None, 6.0..=11.0),
            Self::Pencil => traits([0.06, 0.06], None, 5.0..=6.5),
            Self::Books => traits([1.3, 1.5], Some([0.7, 1.0]), 2.5..=6.0),
            Self::Cup => traits([0.77, 0.5], None, 2.8..=3.6),
            Self::Button => traits([0.5, 0.1], None, 1.0..=1.6),
            Self::Reel => traits([0.45, 0.45], Some([0.3, 0.3]), 1.2..=2.2),
            Self::Ball => traits([0.5, 0.5], None, 3.0..=7.0),
            Self::Plate => traits([5.4, 5.4], Some([3.0, 3.0]), 0.7..=0.9),
            Self::Packet => traits([0.34, 0.12], None, 8.0..=10.0),
            Self::Carton => traits([0.6, 0.46], Some([0.6, 0.46]), 9.0..=17.0),
            Self::Crate => traits([0.95, 0.8], None, 9.0..=15.0),
            Self::Roll => traits([0.06, 0.06], None, 50.0..=66.0),
            Self::Frame => traits([0.4, 0.04], None, 14.0..=28.0),
            Self::Plant => traits([0.32, 0.32], None, 22.0..=36.0),
            Self::Lamp => traits([0.16, 0.16], None, 48.0..=56.0),
            Self::Table => traits([2.4, 3.1], Some([2.4, 3.1]), 9.0..=14.0),
            Self::Sofa => traits([1.3, 0.56], None, 26.0..=30.0),
            Self::Shelf => traits([0.22, 0.085], Some([0.22, 0.085]), 40.0..=66.0),
            Self::Desk => traits([1.1, 0.52], Some([1.1, 0.52]), 24.0..=28.0),
            Self::Chair => traits([0.24, 0.24], None, 28.0..=31.0),
            Self::Bed => traits([0.58, 1.2], None, 26.0..=30.0),
            Self::Wardrobe => traits([0.36, 0.17], Some([0.36, 0.17]), 58.0..=66.0),
            Self::Pillow => traits([2.3, 1.6], Some([1.8, 1.1]), 3.6..=5.0),
            Self::Chest => traits([0.95, 0.51], Some([0.95, 0.5]), 14.0..=18.0),
            Self::Stall => traits([0.5, 0.375], None, 9.0..=14.0),
            Self::Wheel => traits([0.46, 0.15], None, 24.0..=34.0),
            Self::Carousel => traits([0.46, 0.46], None, 14.0..=24.0),
            Self::Boot => traits([0.2, 0.36], None, 9.0..=12.0),
            Self::Umbrella => traits([0.07, 0.054], None, 26.0..=30.0),
            Self::Plank => traits([0.122, 0.022], None, 10.0..=20.0),
        }
    }

    /// Heights that it has in a house, in metres of the game.
    pub fn sizes(self) -> RangeInclusive<f32> {
        self.traits().sizes
    }

    /// Whether a wall of the road can stand on it.
    fn carries_walls(self) -> bool {
        matches!(self, Self::Table | Self::Desk)
    }

    /// Whether it looks as if it could have fallen there.
    fn may_lie(self) -> bool {
        matches!(
            self,
            Self::Cube
                | Self::Pencil
                | Self::Cup
                | Self::Button
                | Self::Reel
                | Self::Packet
                | Self::Boot
                | Self::Umbrella
                | Self::Plank
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pose {
    #[default]
    Standing,
    /// On its largest side.
    Lying,
}

/// What an object is put on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Rest {
    #[default]
    Floor,
    /// The highest object that is there already.
    Top,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Object {
    pub kind: ObjectKind,
    pub paint: Paint,
    pub pose: Pose,
    /// Its middle, towards the east and the south.
    pub at: Vec2,
    /// In degrees.
    pub turn: f32,
    /// Its height when it stands, in metres.
    pub size: f32,
    /// The height of what it is on.
    pub base: f32,
}

/// A box that only turns around the vertical.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Room {
    pub(crate) at: Vec2,
    pub(crate) ahead: Vec2,
    /// Aside, then ahead.
    pub(crate) half: Vec2,
    pub(crate) heights: [f32; 2],
}

impl Room {
    fn corners(&self) -> [Vec2; 4] {
        let [aside, ahead] = [self.ahead.perp() * self.half.x, self.ahead * self.half.y];
        [aside + ahead, aside - ahead, -aside - ahead, ahead - aside].map(|to| self.at + to)
    }

    /// Quick to tell, unlike whether it meets the road there or what stands beside it.
    pub(crate) fn is_near(&self, road: &Sample) -> bool {
        const WIDEST: f32 = 20.0;
        let away = self.half.length() + WIDEST;
        self.at.distance_squared(road.position.xz()) < away * away
    }

    /// Both are convex, so one of their sides separates them when they are apart.
    pub(crate) fn meets(&self, other: &Self) -> bool {
        let [low, high] = [self.heights, other.heights];
        let reach = self.half.length() + other.half.length();
        if low[1] <= high[0] || high[1] <= low[0] || self.at.distance(other.at) >= reach {
            return false;
        }
        let axes = [
            self.ahead,
            self.ahead.perp(),
            other.ahead,
            other.ahead.perp(),
        ];
        axes.iter().all(|axis| {
            let shadow = |room: &Self| {
                let along = room.corners().map(|corner| corner.dot(*axis));
                [
                    along.into_iter().fold(f32::MAX, f32::min),
                    along.into_iter().fold(f32::MIN, f32::max),
                ]
            };
            let [a, b] = [shadow(self), shadow(other)];
            a[1] > b[0] && b[1] > a[0]
        })
    }
}

impl Object {
    /// From its middle to the sides of the box around it, seen from above, then its height.
    fn extent(&self) -> (Vec2, f32) {
        let half = self.kind.traits().half * self.size;
        match self.pose {
            Pose::Standing => (half, self.size),
            Pose::Lying => (Vec2::new(half.x, self.size / 2.0), 2.0 * half.y),
        }
    }

    pub fn top(&self) -> f32 {
        self.base + self.extent().1
    }

    pub(crate) fn room(&self) -> Room {
        Room {
            at: self.at,
            // What was towards +Z once it is turned.
            ahead: Vec2::from_angle(-self.turn.to_radians()).rotate(Vec2::Y),
            half: self.extent().0,
            heights: [self.base, self.top()],
        }
    }

    /// Of the circle around it, seen from above.
    pub fn radius(&self) -> f32 {
        self.extent().0.length()
    }

    /// Whether something can stand on it there.
    fn holds(&self, at: Vec2) -> bool {
        let half = match (self.pose, self.kind) {
            (Pose::Standing, _) => self.kind.traits().top.map(|top| top * self.size),
            (Pose::Lying, ObjectKind::Shelf | ObjectKind::Cube) => Some(self.extent().0),
            (Pose::Lying, _) => None,
        };
        let from = at - self.at;
        let ahead = self.room().ahead;
        half.is_some_and(|half| {
            from.dot(ahead).abs() <= half.y && from.dot(ahead.perp()).abs() <= half.x
        })
    }
}

/// What a stroke is painted on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Surface {
    Floor,
    Lap,
    Fork(u8),
}

/// A line of paint. A later one covers those before it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    pub on: Surface,
    pub paint: Paint,
    pub width: f32,
    /// Towards the east and the south on the floor. On a road, metres from its start, then to the
    /// right of its middle.
    pub along: Vec<[f32; 2]>,
}

impl Stroke {
    fn length(&self) -> f32 {
        let steps = self.along.windows(2);
        steps
            .map(|pair| Vec2::from(pair[0]).distance(pair[1].into()))
            .sum()
    }
}

/// Objects that share their kind and their colour, to keep files short.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Objects {
    kind: ObjectKind,
    paint: Paint,
    #[serde(default)]
    pose: Pose,
    #[serde(default)]
    on: Rest,
    /// East, south, turn and size of each one.
    at: Vec<[f32; 4]>,
}

/// Costs nothing to check, unlike the roads.
pub(crate) fn check_counts(objects: &[Objects], strokes: &[Stroke]) -> Result<(), TrackError> {
    let count = objects.iter().map(|row| row.at.len()).sum();
    if count > MOST_OBJECTS {
        return Err(TrackError::ObjectCount(count));
    }
    if strokes.len() > MOST_STROKES {
        return Err(TrackError::StrokeCount(strokes.len()));
    }
    // Also refuses what is not a number.
    let length: f32 = strokes.iter().map(Stroke::length).sum();
    if (0.0..=MOST_PAINT).contains(&length) {
        Ok(())
    } else {
        Err(TrackError::TooMuchPaint)
    }
}

/// Lays groups of objects at random along a gesture.
#[derive(Clone, Debug)]
pub struct Brush<'a> {
    pub kinds: &'a [ObjectKind],
    pub paints: &'a [Paint],
    /// How far from the gesture a group may be.
    pub reach: f32,
    /// Between two groups, on average.
    pub gap: f32,
}

impl Track {
    /// Comes after the roads and what is built on them.
    pub(crate) fn settle(&mut self, interior: Option<Interior>) -> Result<(), TrackError> {
        if let Some(interior) = interior {
            interior.check(self)?;
            self.interior = Some(interior);
        }
        Ok(())
    }

    /// Comes after everything that is built.
    pub(crate) fn decorate(
        &mut self,
        objects: Vec<Objects>,
        strokes: Vec<Stroke>,
    ) -> Result<(), TrackError> {
        for row in objects {
            for [x, z, turn, size] in row.at {
                let at = Vec2::new(x, z);
                let wrong = TrackError::Object(x, z);
                let base = match row.on {
                    Rest::Floor => self.ground(at),
                    Rest::Top => match self.top_under(at, f32::MAX) {
                        Some(top) => top,
                        None => return Err(wrong),
                    },
                };
                let object = Object {
                    kind: row.kind,
                    paint: row.paint,
                    pose: row.pose,
                    at,
                    turn,
                    size,
                    base,
                };
                if !self.has_room_for(&object) {
                    return Err(wrong);
                }
                self.objects.push(object);
            }
        }
        if let Some(wrong) = strokes.iter().position(|stroke| !self.can_take(stroke)) {
            return Err(TrackError::Stroke(wrong));
        }
        self.strokes = strokes;
        Ok(())
    }

    pub fn objects(&self) -> &[Object] {
        &self.objects
    }

    pub fn strokes(&self) -> &[Stroke] {
        &self.strokes
    }

    pub fn interior(&self) -> Option<&Interior> {
        self.interior.as_ref()
    }

    /// The highest object that can carry something there, not above `below`.
    fn top_under(&self, at: Vec2, below: f32) -> Option<f32> {
        let holding = self.objects.iter().filter(|object| object.holds(at));
        let tops = holding.map(Object::top).filter(|top| *top <= below);
        tops.max_by(f32::total_cmp)
    }

    /// The height of what is there below a road: a piece of furniture, or else the ground.
    pub fn footing(&self, at: Vec2, below: f32) -> f32 {
        let ground = self.ground(at);
        let ground = if ground <= below { ground } else { FLOOR };
        let carries = |object: &&Object| object.kind.carries_walls() && object.holds(at);
        let tops = self.objects.iter().filter(carries).map(Object::top);
        tops.filter(|top| *top <= below).fold(ground, f32::max)
    }

    /// What a brush would add. The same seed gives the same objects.
    pub fn brushed(&self, brush: &Brush, gesture: &[Vec2], seed: u64) -> Vec<Object> {
        /// Of the objects that can, how many lie on their side.
        const FALLEN: f32 = 0.35;
        /// Of the objects around the first one of a group.
        const MOST: f32 = 5.0;
        let mut lots = Lots(seed);
        let mut laid: Vec<Object> = Vec::new();
        let mut wait = 0.0;
        for spot in steps(gesture) {
            wait -= 1.0;
            if wait > 0.0 {
                continue;
            }
            wait = brush.gap * (0.4 + 1.2 * lots.share());
            let away = brush.reach * lots.share().sqrt();
            let middle = spot + lots.around(away);
            let mut first: Option<Object> = None;
            // Uneven, and small more often than large.
            let others = (MOST * lots.share() * lots.share()).round() as usize;
            for _ in 0..=others {
                let (Some(kind), Some(paint)) = (lots.pick(brush.kinds), lots.pick(brush.paints))
                else {
                    return laid;
                };
                let (low, high) = (*kind.sizes().start(), *kind.sizes().end());
                let is_fallen = kind.may_lie() && lots.share() < FALLEN;
                // Few digits keep the file short.
                let tenth = |metres: f32| (metres * 10.0).round() / 10.0;
                let mut object = Object {
                    kind,
                    paint,
                    pose: if is_fallen {
                        Pose::Lying
                    } else {
                        Pose::Standing
                    },
                    at: middle,
                    turn: (360.0 * lots.share()).floor(),
                    size: tenth(low + (high - low) * lots.share()),
                    base: FLOOR,
                };
                if let Some(first) = first {
                    let away = first.radius() + object.radius() * (1.0 + lots.share());
                    object.at = first.at + lots.around(away);
                }
                object.at = Vec2::new(tenth(object.at.x), tenth(object.at.y));
                object.base = self.ground(object.at);
                let room = object.room();
                let mut others = self.objects.iter().chain(&laid);
                let is_free = !others.any(|other| other.room().meets(&room))
                    && !self.props.iter().any(|prop| prop.room().meets(&room));
                let count = self.objects.len() + laid.len();
                if count < MOST_OBJECTS && is_free && self.has_room_for(&object) {
                    laid.push(object);
                    first = first.or(Some(object));
                }
            }
        }
        laid
    }

    /// Whether an object is one of the house, and touches neither a road nor what stands beside it.
    /// It may stand under a bridge.
    fn has_room_for(&self, object: &Object) -> bool {
        let is_sound = FURTHEST.contains(&object.at.x)
            && FURTHEST.contains(&object.at.y)
            && (0.0..360.0).contains(&object.turn)
            && SIZES.contains(&object.size);
        if !is_sound {
            return false;
        }
        let room = object.room();
        let is_inside = self
            .interior
            .as_ref()
            .is_none_or(|interior| interior.holds(room.corners(), object.top()));
        let is_in_steps = self.treads().any(|tread| tread.room().meets(&room));
        is_inside && !is_in_steps && !self.is_on_road(&room) && !self.is_in_wall(object, &room)
    }

    fn is_on_road(&self, room: &Room) -> bool {
        let mut roads = std::iter::once(self.samples()).chain(self.forks());
        roads.any(|road| {
            road.iter()
                .step_by(COARSE)
                .any(|s| room.is_near(s) && room.meets(&around(s)))
        })
    }

    fn is_in_wall(&self, object: &Object, room: &Room) -> bool {
        let stands = |s: &Sample, middle: Vec3, thickness: f32, height: f32| {
            let bottom = if object.kind.carries_walls() {
                s.position.y
            } else {
                FLOOR
            };
            room.meets(&Room {
                at: middle.xz(),
                ahead: s.forward.xz().normalize_or(Vec2::Y),
                half: Vec2::new(thickness / 2.0, STRIDE),
                heights: [bottom, s.position.y + height],
            })
        };
        let along = |way, from, to| {
            let road = self.stretch(way, from, to).step_by(COARSE);
            road.filter(|s| room.is_near(s))
        };
        let is_in_wall = self.walls().iter().any(|wall| {
            along(wall.way, wall.from, wall.to)
                .any(|s| stands(s, wall.beside(s), wall.thickness, wall.height))
        });
        is_in_wall
            || self.tunnels().iter().any(|tunnel| {
                along(tunnel.way, tunnel.from, tunnel.to).any(|s| {
                    [-1.0, 1.0].iter().any(|side| {
                        let out = s.half_width + VERGE + TUNNEL_SIDE / 2.0;
                        stands(s, s.across(side * out), TUNNEL_SIDE, HEADROOM + SLAB)
                    })
                })
            })
    }

    fn can_take(&self, stroke: &Stroke) -> bool {
        let (along, across) = match stroke.on {
            Surface::Floor => (FURTHEST, FURTHEST),
            Surface::Lap => (0.0..=self.length(), -10.0..=10.0),
            Surface::Fork(fork) => match self.fork(Way::Fork(fork)) {
                Some(fork) => (0.0..=fork.length(), -10.0..=10.0),
                None => return false,
            },
        };
        let mut points = stroke.along.iter();
        WIDTHS.contains(&stroke.width)
            && stroke.along.len() > 1
            && points.all(|[x, y]| along.contains(x) && across.contains(y))
    }
}

/// What a kart needs around a sample of its road.
pub(crate) fn around(road: &Sample) -> Room {
    let whole = road.half_width + VERGE;
    let lean = whole * road.right.y.abs();
    let y = road.position.y;
    Room {
        at: road.position.xz(),
        ahead: road.forward.xz().normalize_or(Vec2::Y),
        half: Vec2::new(whole, STRIDE),
        heights: [y - lean - SLAB, y + lean + HEADROOM],
    }
}

/// Points of a gesture a metre apart, and its end.
fn steps(gesture: &[Vec2]) -> impl Iterator<Item = Vec2> {
    let between = gesture.windows(2).flat_map(|pair| {
        let count = pair[0].distance(pair[1]).ceil() as usize;
        (0..count).map(move |i| pair[0].lerp(pair[1], i as f32 / count as f32))
    });
    between.chain(gesture.last().copied())
}

/// SplitMix64, by Steele, Lea and Flood.
pub(crate) struct Lots(pub(crate) u64);

impl Lots {
    pub(crate) fn draw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// From 0 to 1, which is left out.
    pub(crate) fn share(&mut self) -> f32 {
        (self.draw() >> 40) as f32 / (1_u32 << 24) as f32
    }

    /// This far in any direction.
    fn around(&mut self, away: f32) -> Vec2 {
        Vec2::from_angle(std::f32::consts::TAU * self.share()) * away
    }

    pub(crate) fn pick<T: Copy>(&mut self, from: &[T]) -> Option<T> {
        from.get((self.draw() % from.len().max(1) as u64) as usize)
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turned_boxes_meet_only_where_they_touch() {
        let room = |x: f32, turn: f32, heights: [f32; 2]| Room {
            at: Vec2::new(x, 0.0),
            ahead: Vec2::from_angle(turn.to_radians()),
            half: Vec2::new(1.0, 2.0),
            heights,
        };
        let low = [0.0, 1.0];
        let here = room(0.0, 90.0, low);
        // Its half is 1 m wide towards the other one, which shows a side or a corner.
        assert!(here.meets(&room(1.9, 90.0, low)) && !here.meets(&room(2.1, 90.0, low)));
        assert!(here.meets(&room(2.9, 0.0, low)) && !here.meets(&room(3.1, 0.0, low)));
        assert!(here.meets(&room(3.0, 45.0, low)) && !here.meets(&room(3.2, 45.0, low)));
        assert!(!here.meets(&room(0.0, 0.0, [1.0, 2.0])));
        assert!(!here.meets(&room(0.0, 0.0, [-1.0, 0.0])));
        assert!(here.meets(&room(0.0, 0.0, [0.9, 2.0])));
    }

    #[test]
    fn a_kart_needs_more_height_where_the_road_leans() {
        let (sin, cos) = 0.3_f32.sin_cos();
        let road = Sample {
            position: Vec3::Y * 4.0,
            forward: Vec3::NEG_Z,
            right: Vec3::new(cos, sin, 0.0),
            half_width: 8.0,
        };
        let [low, high] = around(&road).heights;
        let lean = 10.0 * sin;
        assert!((low - (4.0 - lean - SLAB)).abs() < 1e-4);
        assert!((high - (4.0 + lean + HEADROOM)).abs() < 1e-4);
    }

    #[test]
    fn what_a_brush_lays_never_overlaps() {
        let house = include_str!("../../../tracks/house.toml");
        let track = Track::parse(house).unwrap();
        let brush = Brush {
            kinds: &ObjectKind::ALL,
            paints: &Paint::ALL,
            reach: 15.0,
            gap: 1.0,
        };
        let laid = track.brushed(
            &brush,
            &[Vec2::new(-45.0, 200.0), Vec2::new(200.0, -140.0)],
            7,
        );
        assert!(laid.len() > 20, "{}", laid.len());
        let all: Vec<_> = track.objects().iter().chain(&laid).collect();
        for (i, one) in all.iter().enumerate().skip(track.objects().len()) {
            let room = one.room();
            assert!(all[..i].iter().all(|other| !other.room().meets(&room)));
            assert!(track.props().iter().all(|prop| !prop.room().meets(&room)));
        }
    }
}
