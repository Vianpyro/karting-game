//! What dresses a track: toys of the house on its floor, and paint. None of it touches a kart.

use std::ops::RangeInclusive;

use glam::Vec2;
use serde::Deserialize;

use crate::track::{Sample, Track, TrackError, Way};
use crate::{FLOOR, SLAB, TUNNEL_SIDE, VERGE};

pub(crate) const MOST_OBJECTS: usize = 800;
const MOST_STROKES: usize = 200;
/// Of all the strokes together, in metres, since each one is cut in small pieces to be drawn.
const MOST_PAINT: f32 = 10_000.0;
/// The furthest roads end 1000 m from the first cell.
const FURTHEST: RangeInclusive<f32> = -1_200.0..=1_200.0;
const SIZES: RangeInclusive<f32> = 1.0..=30.0;
const WIDTHS: RangeInclusive<f32> = 0.2..=12.0;
/// Between a toy and the road that passes over it.
const UNDER: f32 = 0.5;
/// Samples between two that are checked against a toy.
const COARSE: usize = 4;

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
    /// On its end, with its point up.
    Pencil,
    /// A pile of them.
    Books,
    Cup,
    /// On its edge.
    Button,
    /// Of cotton.
    Reel,
}

impl ObjectKind {
    pub const ALL: [Self; 7] = [
        Self::Cube,
        Self::Tower,
        Self::Pencil,
        Self::Books,
        Self::Cup,
        Self::Button,
        Self::Reel,
    ];

    /// Of the circle it fits in, seen from above, for a height of one metre.
    fn radius(self) -> f32 {
        match self {
            Self::Cube => 0.73,
            Self::Tower => 0.27,
            Self::Pencil => 0.07,
            Self::Books => 0.85,
            Self::Cup => 0.8,
            Self::Button => 0.52,
            Self::Reel => 0.45,
        }
    }
}

/// Stands on the floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Object {
    pub kind: ObjectKind,
    pub paint: Paint,
    /// Its middle, towards the east and the south.
    pub at: Vec2,
    /// In degrees.
    pub turn: f32,
    /// Its height, in metres.
    pub size: f32,
}

impl Object {
    /// Of the circle it fits in, seen from above.
    pub fn radius(&self) -> f32 {
        self.kind.radius() * self.size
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

/// Lays objects at random along a gesture.
#[derive(Clone, Debug)]
pub struct Brush<'a> {
    pub kinds: &'a [ObjectKind],
    pub paints: &'a [Paint],
    pub sizes: RangeInclusive<f32>,
    /// How far from the gesture an object may stand.
    pub reach: f32,
    /// Between two objects.
    pub gap: f32,
}

impl Track {
    /// Comes after everything that is built.
    pub(crate) fn decorate(
        &mut self,
        objects: Vec<Objects>,
        strokes: Vec<Stroke>,
    ) -> Result<(), TrackError> {
        let objects = objects.into_iter().flat_map(|Objects { kind, paint, at }| {
            at.into_iter().map(move |[x, z, turn, size]| Object {
                kind,
                paint,
                at: Vec2::new(x, z),
                turn,
                size,
            })
        });
        self.objects = objects.collect();
        if let Some(wrong) = self
            .objects
            .iter()
            .find(|object| !self.has_room_for(object))
        {
            return Err(TrackError::Object(wrong.at.x, wrong.at.y));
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

    /// What a brush would add. The same seed gives the same objects.
    pub fn brushed(&self, brush: &Brush, gesture: &[Vec2], seed: u64) -> Vec<Object> {
        let mut lots = Lots(seed);
        let mut all = self.objects.clone();
        for spot in steps(gesture) {
            let away = brush.reach * lots.share().sqrt();
            let (sin, cos) = (std::f32::consts::TAU * lots.share()).sin_cos();
            let (low, high) = (brush.sizes.start(), brush.sizes.end());
            let (Some(kind), Some(paint)) = (lots.pick(brush.kinds), lots.pick(brush.paints))
            else {
                break;
            };
            // Whole numbers keep the file short.
            let object = Object {
                kind,
                paint,
                at: (away * Vec2::new(cos, sin) + spot).round(),
                turn: (360.0 * lots.share()).floor(),
                size: (low + (high - low) * lots.share()).round(),
            };
            let is_apart = |other: &Object| {
                object.at.distance(other.at) >= object.radius() + other.radius() + brush.gap
            };
            if all.len() < MOST_OBJECTS && all.iter().all(is_apart) && self.has_room_for(&object) {
                all.push(object);
            }
        }
        all.split_off(self.objects.len())
    }

    /// Whether an object is one of the house, and touches neither a road nor what stands beside it.
    /// It may stand under a bridge.
    fn has_room_for(&self, object: &Object) -> bool {
        let is_sound = FURTHEST.contains(&object.at.x)
            && FURTHEST.contains(&object.at.y)
            && (0.0..360.0).contains(&object.turn)
            && SIZES.contains(&object.size);
        let top = FLOOR + object.size;
        let is_near = |road: &Sample, side: f32| {
            let middle = Vec2::new(road.position.x, road.position.z);
            middle.distance(object.at) < road.half_width + VERGE + side + object.radius()
        };
        let is_on_road = || {
            let mut roads = std::iter::once(self.samples()).chain(self.forks());
            roads.any(|road| {
                road.iter().step_by(COARSE).any(|s| {
                    let lowest = s.position.y - s.half_width * s.right.y.abs() - SLAB - UNDER;
                    top > lowest && is_near(s, 0.0)
                })
            })
        };
        // These go down to the floor.
        let is_in_wall = || {
            let walls = self.walls().iter();
            let walls = walls.map(|w| (w.way, w.from, w.to, w.offset.abs() + w.thickness / 2.0));
            let tunnels = self.tunnels().iter();
            let tunnels = tunnels.map(|t| (t.way, t.from, t.to, VERGE + TUNNEL_SIDE));
            walls.chain(tunnels).any(|(way, from, to, out)| {
                self.stretch(way, from, to)
                    .step_by(COARSE)
                    .any(|s| is_near(s, out - VERGE))
            })
        };
        is_sound && !is_on_road() && !is_in_wall()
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

/// Points of a gesture a metre apart, and its end.
fn steps(gesture: &[Vec2]) -> impl Iterator<Item = Vec2> {
    let between = gesture.windows(2).flat_map(|pair| {
        let count = pair[0].distance(pair[1]).ceil() as usize;
        (0..count).map(move |i| pair[0].lerp(pair[1], i as f32 / count as f32))
    });
    between.chain(gesture.last().copied())
}

/// SplitMix64, by Steele, Lea and Flood.
struct Lots(u64);

impl Lots {
    fn draw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// From 0 to 1, which is left out.
    fn share(&mut self) -> f32 {
        (self.draw() >> 40) as f32 / (1_u32 << 24) as f32
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> Option<T> {
        from.get((self.draw() % from.len().max(1) as u64) as usize)
            .copied()
    }
}
