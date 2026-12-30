//! The track file: roads made of pieces laid one after the other on a grid. Each piece starts where
//! the previous one ends, and its height, banking and width ease into those of its neighbours. A lap
//! that does not come back to its start is a stage. Objects and paint come last.

use std::f32::consts::FRAC_PI_2;
use std::ops::{Range, RangeInclusive};

use glam::{IVec2, Vec2, Vec3};
use serde::Deserialize;

use crate::VERGE;
use crate::build::{BoostPad, Casing, Gap, ItemRow, Masonry, Tunnel, Visibility, Wall};
use crate::decor::{Objects, Stroke, check_counts};
use crate::interior::Interior;
use crate::props::PropKind;
use crate::road::{Curve, Station};
use crate::storey::{Storey, check_storeys};
use crate::track::{Route, Track, TrackError, Way, check_forks};

/// Half the side of a cell. Roads go from the middle of one side to the middle of another, so every
/// end is a whole number of these.
const HALF_CELL: f32 = 10.0;
const LEVEL: f32 = 2.0;
/// The floor is a little below the first.
const LEVELS: RangeInclusive<i32> = 0..=40;
/// In half cells.
const FURTHEST: i32 = 100;
const PIECES: RangeInclusive<usize> = 1..=256;
const SIZES: RangeInclusive<u8> = 1..=4;
const JUMPS: RangeInclusive<u8> = 1..=2;
/// Between two stations of a piece, in metres.
const STEP: f32 = 0.25;
/// Half cells that a shift goes ahead, then aside.
const SHIFT: IVec2 = IVec2::new(6, 2);
const WALL_THICKNESS: f32 = 3.0;
const WALL_HEIGHT: f32 = 8.0;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    theme: String,
    lap: Lap,
    #[serde(default)]
    forks: Vec<Fork>,
    room: Option<Interior>,
    #[serde(default)]
    storeys: Vec<Storey>,
    #[serde(default)]
    objects: Vec<Objects>,
    #[serde(default)]
    strokes: Vec<Stroke>,
}

/// Comes back to its start, or is raced once.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lap {
    from: From,
    /// What holds it up. A road without any floats.
    #[serde(default)]
    held_by: Vec<PropKind>,
    pieces: Vec<Piece>,
}

/// Leaves the lap between two of its pieces and joins it again between two others.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fork {
    from: From,
    #[serde(default)]
    held_by: Vec<PropKind>,
    #[serde(default)]
    visibility: Visibility,
    pieces: Vec<Piece>,
}

/// The first cell of a road, and which way it is crossed.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct From {
    cell: [i8; 2],
    #[serde(default)]
    level: u8,
    facing: Facing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Facing {
    North,
    East,
    South,
    West,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Piece {
    shape: Shape,
    /// In levels, from its start to its end.
    #[serde(default)]
    rise: i8,
    #[serde(default)]
    width: Width,
    /// In its middle.
    on: Option<Fitting>,
    cover: Option<Cover>,
    left: Option<Side>,
    right: Option<Side>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
enum Shape {
    /// One cell.
    Straight,
    /// A quarter of a circle in a square of `size` cells.
    Turn {
        to: Hand,
        size: u8,
        #[serde(default)]
        lean: Lean,
    },
    /// Three cells ahead and one aside.
    Shift {
        to: Hand,
        #[serde(default)]
        lean: Lean,
    },
    /// No road for this many cells.
    Jump { cells: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Hand {
    Left,
    Right,
}

/// How much a turn is lowered on its inner side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Lean {
    #[default]
    Flat,
    Slight,
    Strong,
    Steep,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Width {
    Narrow,
    #[default]
    Normal,
    Wide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Fitting {
    Boxes(u8),
    Boost(Lane),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Lane {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Cover {
    Tunnel,
    ShoeBox,
    Cupboard,
}

impl Cover {
    fn casing(self) -> Casing {
        match self {
            Self::Tunnel => Casing::Carton,
            Self::ShoeBox => Casing::ShoeBox,
            Self::Cupboard => Casing::Cupboard,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Side {
    Wall,
    Books,
    Shelf,
}

impl Side {
    fn masonry(self) -> Masonry {
        match self {
            Self::Wall => Masonry::Plaster,
            Self::Books => Masonry::Books,
            Self::Shelf => Masonry::Shelf,
        }
    }
}

/// Between two pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge {
    /// In half cells, towards the east and the south.
    at: IVec2,
    level: i32,
    facing: Facing,
}

/// The pieces of a road once they are laid.
struct Laid {
    curve: Curve,
    /// The first station of each piece, then what follows the last one.
    firsts: Vec<usize>,
}

/// What the ends of a road are eased into.
#[derive(Clone, Copy)]
enum Ends {
    /// Each other.
    Closed,
    /// Roads that climb this much.
    Open([f32; 2]),
}

impl Facing {
    fn ahead(self) -> IVec2 {
        match self {
            Self::North => IVec2::NEG_Y,
            Self::East => IVec2::X,
            Self::South => IVec2::Y,
            Self::West => IVec2::NEG_X,
        }
    }

    fn turned(self, to: Hand) -> Self {
        let right = match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        };
        match to {
            Hand::Right => right,
            Hand::Left => right.turned(Hand::Right).turned(Hand::Right),
        }
    }
}

impl Hand {
    /// Positive to the right.
    fn sign(self) -> i32 {
        match self {
            Self::Left => -1,
            Self::Right => 1,
        }
    }
}

impl Lean {
    fn degrees(self) -> f32 {
        match self {
            Self::Flat => 0.0,
            Self::Slight => 8.0,
            Self::Strong => 20.0,
            Self::Steep => 32.0,
        }
    }
}

impl Width {
    fn half(self) -> f32 {
        match self {
            Self::Narrow => 5.0,
            Self::Normal => 6.5,
            Self::Wide => 8.0,
        }
    }
}

impl From {
    fn edge(self) -> Edge {
        let centre = 2 * IVec2::from(self.cell.map(i32::from));
        Edge {
            at: centre - self.facing.ahead(),
            level: self.level.into(),
            facing: self.facing,
        }
    }
}

impl Edge {
    fn position(self) -> Vec3 {
        let at = self.at.as_vec2() * HALF_CELL;
        Vec3::new(at.x, self.level as f32 * LEVEL, at.y)
    }

    /// The end of a piece that starts here.
    fn after(self, piece: &Piece) -> Self {
        let ahead = self.facing.ahead();
        let reach = piece.shape.reach();
        Self {
            at: self.at + ahead * reach.x + ahead.perp() * reach.y,
            level: self.level + i32::from(piece.rise),
            facing: match piece.shape {
                Shape::Turn { to, .. } => self.facing.turned(to),
                Shape::Straight | Shape::Shift { .. } | Shape::Jump { .. } => self.facing,
            },
        }
    }
}

impl Piece {
    fn is_jump(&self) -> bool {
        matches!(self.shape, Shape::Jump { .. })
    }
}

impl Shape {
    /// Half cells ahead, then to the right.
    fn reach(self) -> IVec2 {
        match self {
            Self::Straight => IVec2::new(2, 0),
            Self::Turn { to, size, .. } => {
                let radius = 2 * i32::from(size) - 1;
                IVec2::new(radius, to.sign() * radius)
            }
            Self::Shift { to, .. } => IVec2::new(SHIFT.x, to.sign() * SHIFT.y),
            Self::Jump { cells } => IVec2::new(2 * i32::from(cells), 0),
        }
    }

    /// Seen from above.
    fn length(self) -> f32 {
        let reach = self.reach().as_vec2().abs() * HALF_CELL;
        match self {
            Self::Straight | Self::Jump { .. } => reach.x,
            Self::Turn { .. } => reach.x * FRAC_PI_2,
            Self::Shift { .. } => 2.0 * bend(reach) * (2.0 * (reach.y / reach.x).atan()),
        }
    }

    /// Metres ahead and to the right, after `along` metres.
    fn at(self, along: f32) -> Vec2 {
        let reach = self.reach().as_vec2() * HALF_CELL;
        let arc = |radius: f32, along: f32| {
            let (sin, cos) = (along / radius).sin_cos();
            Vec2::new(radius * sin, (radius * (1.0 - cos)).copysign(reach.y))
        };
        match self {
            Self::Straight | Self::Jump { .. } => Vec2::new(along, 0.0),
            Self::Turn { .. } => arc(reach.x, along),
            Self::Shift { .. } => {
                let radius = bend(reach.abs());
                let left = self.length() - along;
                if along < left {
                    arc(radius, along)
                } else {
                    reach - arc(radius, left)
                }
            }
        }
    }

    /// The banking in radians, `share` of the way through. Positive lowers the right side.
    fn bank(self, share: f32) -> f32 {
        let (to, lean) = match self {
            Self::Straight | Self::Jump { .. } => return 0.0,
            Self::Turn { to, lean, .. } => (to, lean),
            Self::Shift { to, lean } => (to, lean),
        };
        let side = if matches!(self, Self::Shift { .. }) && share > 0.5 {
            -to.sign()
        } else {
            to.sign()
        };
        side as f32 * lean.degrees().to_radians()
    }
}

/// The radius of the two arcs of a shift.
fn bend(reach: Vec2) -> f32 {
    reach.length_squared() / (4.0 * reach.y)
}

impl Lane {
    /// As a share of half the road.
    fn offset(self) -> f32 {
        match self {
            Self::Left => -0.3,
            Self::Middle => 0.0,
            Self::Right => 0.3,
        }
    }
}

impl Track {
    pub fn parse(source: &str) -> Result<Self, TrackError> {
        let definition: Definition =
            toml::from_str(source).map_err(|e| TrackError::Syntax(e.message().to_owned()))?;
        let forks = &definition.forks;
        let count =
            definition.lap.pieces.len() + forks.iter().map(|f| f.pieces.len()).sum::<usize>();
        if !PIECES.contains(&count) {
            return Err(TrackError::PieceCount(count));
        }
        check_forks(forks.len())?;
        check_counts(&definition.objects, &definition.strokes)?;
        check_storeys(&definition.storeys)?;
        definition
            .room
            .as_ref()
            .map_or(Ok(()), Interior::check_size)?;
        let pieces = &definition.lap.pieces;
        let edges = edges(definition.lap.from, pieces)?;
        let (route, ends) = if edges[0] == edges[pieces.len()] {
            (Route::Circuit, Ends::Closed)
        } else {
            (Route::Stage, Ends::Open([0.0; 2]))
        };
        let laid = Laid::new(&edges, pieces, ends);
        let mut track = Self::along(definition.theme, &laid.curve, route)?;
        let mut built = Built::default();
        laid.equip(&mut track, Way::Lap, pieces, &mut built)?;

        for (i, fork) in forks.iter().enumerate() {
            let wrong = |e| TrackError::Fork(i, Box::new(e));
            let own = self::edges(fork.from, &fork.pieces).map_err(wrong)?;
            let on_lap = |edge: &Edge| edges.iter().position(|other| other == edge);
            let met = on_lap(&own[0]).zip(on_lap(&own[fork.pieces.len()]));
            let (leaves, joins) = met.ok_or_else(|| wrong(TrackError::ForkEnds))?;
            let distances = [leaves, joins].map(|edge| laid.start_of(edge));
            track.check_ends(distances).map_err(wrong)?;
            let climbs = [leaves, joins].map(|edge| climb_at(pieces, edge, ends));
            let own = Laid::new(&own, &fork.pieces, Ends::Open(climbs));
            let way = track.add_fork(distances, fork.visibility, &own.curve)?;
            own.equip(&mut track, way, &fork.pieces, &mut built)
                .map_err(wrong)?;
        }
        track.build(built.tunnels, built.walls, built.gaps)?;
        track.settle(definition.room)?;
        track.raise(definition.storeys)?;
        track.decorate(definition.objects, definition.strokes)?;
        let roads = (0..).map(Way::Fork).zip(&definition.forks);
        track.prop(Way::Lap, &definition.lap.held_by);
        for (way, fork) in roads {
            track.prop(way, &fork.held_by);
        }
        Ok(track)
    }
}

#[derive(Default)]
struct Built {
    tunnels: Vec<Tunnel>,
    walls: Vec<Wall>,
    gaps: Vec<Gap>,
}

/// Where each piece starts, then where the last one ends.
fn edges(from: From, pieces: &[Piece]) -> Result<Vec<Edge>, TrackError> {
    let mut edges = vec![from.edge()];
    for (i, piece) in pieces.iter().enumerate() {
        if matches!(piece.shape, Shape::Turn { size, .. } if !SIZES.contains(&size)) {
            return Err(TrackError::TurnSize(i));
        }
        if let Shape::Jump { cells } = piece.shape
            && (!JUMPS.contains(&cells)
                || piece.on.is_some()
                || i.checked_sub(1)
                    .is_some_and(|before| pieces[before].is_jump()))
        {
            return Err(TrackError::Jump(i));
        }
        let edge = edges[i].after(piece);
        if edge.at.abs().max_element() > FURTHEST || !LEVELS.contains(&edge.level) {
            return Err(TrackError::OutOfBounds(i));
        }
        edges.push(edge);
    }
    Ok(edges)
}

/// The pieces before and after an edge.
fn beside(pieces: &[Piece], edge: usize, ends: Ends) -> [Option<&Piece>; 2] {
    let count = pieces.len();
    match ends {
        Ends::Closed => [
            pieces.get((edge + count - 1) % count),
            pieces.get(edge % count),
        ],
        Ends::Open(_) => [
            edge.checked_sub(1).and_then(|before| pieces.get(before)),
            pieces.get(edge),
        ],
    }
}

/// How steep the road is at an edge, in metres up for each metre ahead. A road that goes on climbing
/// keeps climbing there. At the top, at the bottom and beside a level piece, it is level. Before and
/// after a jump, it goes on as it was.
fn climb_at(pieces: &[Piece], edge: usize, ends: Ends) -> f32 {
    let climb = |piece: &Piece| f32::from(piece.rise) * LEVEL / piece.shape.length();
    let around = beside(pieces, edge, ends);
    if let [Some(before), Some(after)] = around
        && before.is_jump() != after.is_jump()
    {
        let (road, other) = if after.is_jump() {
            (before, (edge + pieces.len() - 1) % pieces.len())
        } else {
            (after, edge + 1)
        };
        let is_between_jumps = beside(pieces, other, ends)
            .into_iter()
            .flatten()
            .any(Piece::is_jump);
        let climb = climb(road);
        return if is_between_jumps {
            climb
        } else {
            // The slope at which a cubic is no longer curved.
            (3.0 * climb - climb_at(pieces, other, ends)) / 2.0
        };
    }
    match (around.map(|piece| piece.map(climb)), ends) {
        ([Some(before), Some(after)], _) => {
            // The harmonic mean keeps the height between those of the two ends.
            if before.min(after) > 0.0 || before.max(after) < 0.0 {
                2.0 * before * after / (before + after)
            } else {
                0.0
            }
        }
        ([None, _], Ends::Open([start, _])) => start,
        ([_, None], Ends::Open([_, end])) => end,
        ([None, _] | [_, None], Ends::Closed) => 0.0,
    }
}

fn mean(values: impl Iterator<Item = f32>) -> f32 {
    let (count, sum) = values.fold((0.0, 0.0), |(n, sum), value| (n + 1.0, sum + value));
    sum / count
}

/// Goes from `edge` at the start to `middle`, and to the other `edge` at the end.
fn ease(edges: [f32; 2], middle: impl Fn(f32) -> f32, share: f32) -> f32 {
    let (edge, t) = if share < 0.5 {
        (edges[0], share * 2.0)
    } else {
        (edges[1], (1.0 - share) * 2.0)
    };
    edge + (middle(share) - edge) * t * t * (3.0 - 2.0 * t)
}

impl Laid {
    fn new(edges: &[Edge], pieces: &[Piece], ends: Ends) -> Self {
        let mut stations = Vec::new();
        let mut firsts = Vec::new();
        for (i, piece) in pieces.iter().enumerate() {
            firsts.push(stations.len());
            let around = [i, i + 1];
            let near = |edge: usize| beside(pieces, edge, ends).into_iter().flatten();
            let widths = around.map(|edge| mean(near(edge).map(|piece| piece.width.half())));
            let banks = around.map(|edge| {
                let [before, after] = beside(pieces, edge, ends);
                let leans = before.map(|piece| piece.shape.bank(1.0));
                mean(
                    leans
                        .into_iter()
                        .chain(after.map(|piece| piece.shape.bank(0.0))),
                )
            });
            let climbs = around.map(|edge| climb_at(pieces, edge, ends));
            let start = edges[i];
            let ahead = start.facing.ahead().as_vec2();
            let length = piece.shape.length();
            let steps = (length / STEP).ceil() as usize;
            stations.extend((0..steps).map(|step| {
                let share = step as f32 / steps as f32;
                let gone = piece.shape.at(share * length);
                let flat = ahead * gone.x + ahead.perp() * gone.y;
                let up = height(
                    f32::from(piece.rise) * LEVEL,
                    climbs.map(|c| c * length),
                    share,
                );
                Station {
                    at: start.position() + Vec3::new(flat.x, up, flat.y),
                    half_width: ease(widths, |_| piece.width.half(), share),
                    bank: if let Shape::Shift { .. } = piece.shape {
                        sway(banks, piece.shape, share)
                    } else {
                        ease(banks, |share| piece.shape.bank(share), share)
                    },
                }
            }));
        }
        firsts.push(stations.len());
        let curve = match ends {
            Ends::Closed => Curve::closed(stations),
            Ends::Open(_) => {
                let last = stations[stations.len() - 1];
                stations.push(Station {
                    at: edges[pieces.len()].position(),
                    ..last
                });
                Curve::along(stations)
            }
        };
        Self { curve, firsts }
    }

    /// How far a piece starts along the road.
    fn start_of(&self, piece: usize) -> f32 {
        self.curve.start_of(self.firsts[piece])
    }

    /// Puts what its pieces ask for on a road, and lists what stands beside it.
    fn equip(
        &self,
        track: &mut Track,
        way: Way,
        pieces: &[Piece],
        built: &mut Built,
    ) -> Result<(), TrackError> {
        let (mut rows, mut pads) = (Vec::new(), Vec::new());
        for (i, piece) in pieces.iter().enumerate() {
            let distance = f32::midpoint(self.start_of(i), self.start_of(i + 1));
            match piece.on {
                None => {}
                Some(Fitting::Boxes(boxes)) => rows.push(ItemRow { distance, boxes }),
                Some(Fitting::Boost(lane)) => pads.push(BoostPad {
                    distance,
                    offset: lane.offset() * piece.width.half(),
                }),
            }
        }
        track.furnish(way, &rows, &pads)?;

        let stretch = |run: &Range<usize>| {
            let ends = [run.start, run.end].map(|piece| self.start_of(piece));
            ends.map(|metres| track.worth(way, metres))
        };
        for cover in [Cover::Tunnel, Cover::ShoeBox, Cover::Cupboard] {
            for run in runs(pieces, |piece| piece.cover == Some(cover)) {
                let [from, to] = stretch(&run);
                built.tunnels.push(Tunnel {
                    way,
                    from,
                    to,
                    casing: cover.casing(),
                });
            }
        }
        for run in runs(pieces, Piece::is_jump) {
            let [from, to] = [run.start, run.end].map(|piece| self.start_of(piece));
            built.gaps.push(track.gap(way, from, to)?);
        }
        let sides = [(Hand::Left, -1.0), (Hand::Right, 1.0)];
        let looks = [Side::Wall, Side::Books, Side::Shelf];
        for ((side, sign), look) in sides
            .into_iter()
            .flat_map(|side| looks.map(|look| (side, look)))
        {
            let has_wall = |piece: &Piece| {
                let stands = match side {
                    Hand::Left => piece.left,
                    Hand::Right => piece.right,
                };
                stands == Some(look)
            };
            for run in runs(pieces, has_wall) {
                let [from, to] = stretch(&run);
                built.walls.push(Wall {
                    way,
                    from,
                    to,
                    offset: sign * (VERGE + WALL_THICKNESS / 2.0),
                    thickness: WALL_THICKNESS,
                    height: WALL_HEIGHT,
                    made_of: look.masonry(),
                });
            }
        }
        Ok(())
    }
}

/// Neighbours that all pass, so that what stands along them has no gap.
fn runs(pieces: &[Piece], passes: impl Fn(&Piece) -> bool) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for i in (0..pieces.len()).filter(|i| passes(&pieces[*i])) {
        match runs.last_mut() {
            Some(run) if run.end == i => run.end += 1,
            _ => runs.push(i..i + 1),
        }
    }
    runs
}

/// A cubic from 0 to `rise`, with the slope of each end over the whole piece.
fn height(rise: f32, [start, end]: [f32; 2], t: f32) -> f32 {
    let (t2, t3) = (t * t, t * t * t);
    rise * (3.0 * t2 - 2.0 * t3) + start * (t3 - 2.0 * t2 + t) + end * (t3 - t2)
}

/// The banking of a shift, which leans one way then the other.
fn sway(edges: [f32; 2], shape: Shape, share: f32) -> f32 {
    if share < 0.5 {
        ease([edges[0], 0.0], |_| shape.bank(0.0), share * 2.0)
    } else {
        ease([0.0, edges[1]], |_| shape.bank(1.0), share * 2.0 - 1.0)
    }
}
