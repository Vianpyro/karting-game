//! What is fixed to a room and to the roads, beyond what holds them.

use std::f32::consts::FRAC_PI_2;

use glam::{Quat, Vec2, Vec3, Vec3Swizzles};
use sound::Solid;
use track::{
    FLOOR, HEADROOM, Interior, Light, ObjectKind, Opening, OpeningKind, Paint, RoomSide, Sample,
    TUNNEL_SIDE, Track, VERGE,
};

use crate::objects::{Form, Part, Stuff, UPRIGHT, Workbench};
use crate::{SLAB, pieces, stepped};

/// Of wood painted white.
const WHITE: Stuff = Stuff::Lacquer(Paint::Cream);
/// Around a door.
const CASING: f32 = 1.5;

/// The windows, the doors, what runs along the walls, and the lamps.
pub fn fittings(track: &Track) -> Vec<Part> {
    let Some(room) = track.interior() else {
        return Vec::new();
    };
    let openings = room.openings.iter().map(|opening| match opening.kind {
        OpeningKind::Window => window(room, opening),
        OpeningKind::Door => door(room, opening),
    });
    let boards = RoomSide::ALL.map(|wall| boards(room, wall));
    let lamps = room.lights.iter().map(|light| lamp(track, room, light));
    openings.chain(boards).chain(lamps).flatten().collect()
}

/// Works against a wall, at this place along it. +Z comes out of the wall.
fn against(room: &Interior, wall: RoomSide, along: f32) -> Workbench {
    let (across, out) = (room.place(wall), wall.inwards());
    let foot = match wall {
        RoomSide::North | RoomSide::South => Vec3::new(along, FLOOR, across),
        RoomSide::East | RoomSide::West => Vec3::new(across, FLOOR, along),
    };
    Workbench::new(foot, Quat::from_rotation_y(out.x.atan2(out.y)), 1.0)
}

fn window(room: &Interior, opening: &Opening) -> Vec<Part> {
    const BAR: f32 = 0.7;
    /// What the curtains go beyond.
    const BEYOND: f32 = 3.0;
    let mut bench = against(room, opening.wall, opening.at);
    let half = opening.width / 2.0;
    let middle = f32::midpoint(opening.from, opening.to);
    let tall = (opening.to - opening.from) / 2.0;
    let pane = Vec3::new(half, tall, 0.1);
    bench.cut(Stuff::Glass, Vec3::Y * middle, pane, 0.0);
    for (x, more) in [(-half, BAR), (0.0, 0.0), (half, BAR)] {
        let bar = Vec3::new(BAR, tall + more, 0.6);
        bench.cut(WHITE, Vec3::new(x, middle, 0.0), bar, 0.0);
    }
    for y in [opening.from, middle + tall * 0.4, opening.to] {
        let bar = Vec3::new(half - BAR, BAR, 0.55);
        bench.cut(WHITE, Vec3::Y * y, bar, 0.0);
    }
    let sill = Vec3::new(half + 2.0, 0.4, 1.9);
    bench.cut(WHITE, Vec3::Y * (opening.from - BAR), sill, 0.0);

    let top = (opening.to + BEYOND).min(room.height - 1.0);
    let cloth = Stuff::Thread(room.paper.next(4));
    let rod = (
        Vec3::new(-half - BEYOND, top, 3.2),
        Quat::from_rotation_z(-FRAC_PI_2),
    );
    let long = 2.0 * (half + BEYOND);
    bench.spin(Stuff::Brass, 10, rod, [(0.4, 0.0), (0.4, long)]);
    // One is drawn further than the other.
    for (side, share) in [(-1.0, 0.3), (1.0, 0.17)] {
        const FOLD: f32 = 1.1;
        let folds = (share * opening.width / FOLD).ceil() as usize;
        for fold in 0..folds {
            let x = side * (half + BEYOND - 1.0 - fold as f32 * FOLD);
            let (deep, cut) = if fold % 2 == 0 {
                (3.0, 0.0)
            } else {
                (3.4, 0.05)
            };
            let outline = [(0.85, 0.4 + cut), (0.7, top - cut)];
            let foot = (Vec3::new(x, 0.0, deep), Quat::IDENTITY);
            bench.spin(cloth, 10, foot, outline);
        }
    }
    bench.parts
}

fn door(room: &Interior, opening: &Opening) -> Vec<Part> {
    let mut bench = against(room, opening.wall, opening.at);
    let half = opening.width / 2.0;
    let (middle, tall) = (
        f32::midpoint(opening.from, opening.to),
        (opening.to - opening.from) / 2.0,
    );
    bench.cut(
        Stuff::Varnish,
        Vec3::Y * middle,
        Vec3::new(half, tall, 0.4),
        0.0,
    );
    for (low, high) in [(0.08, 0.42), (0.5, 0.92)] {
        let [low, high] = [low, high].map(|share| opening.from + share * 2.0 * tall);
        for side in [-1.0, 1.0] {
            let at = Vec3::new(side * half * 0.46, f32::midpoint(low, high), 0.0);
            let panel = Vec3::new(half * 0.34, (high - low) / 2.0, 0.6);
            bench.cut(Stuff::Varnish, at, panel, 0.0);
        }
    }
    for side in [-1.0, 1.0] {
        let at = Vec3::new(side * (half + CASING / 2.0), middle, 0.0);
        let post = Vec3::new(CASING / 2.0, tall + CASING, 0.8);
        bench.cut(WHITE, at, post, 0.0);
    }
    let lintel = Vec3::new(half, CASING / 2.0, 0.78);
    bench.cut(WHITE, Vec3::Y * (opening.to + CASING / 2.0), lintel, 0.0);
    let knob = (
        Vec3::new(half * 0.86, opening.from + 0.47 * 2.0 * tall, 0.4),
        Quat::from_rotation_x(FRAC_PI_2),
    );
    bench.spin(Stuff::Brass, 16, knob, [(0.4, 0.0), (0.4, 1.4)]);
    bench.spin(Stuff::Brass, 16, knob, [(1.0, 1.4), (0.8, 2.6)]);
    bench.parts
}

/// The skirting, which the doors cut, and the moulding below the ceiling.
fn boards(room: &Interior, wall: RoomSide) -> Vec<Part> {
    const SKIRTING: f32 = 1.4;
    // Those of two walls cross in the corner.
    let lower = match wall {
        RoomSide::North | RoomSide::South => 0.03,
        RoomSide::East | RoomSide::West => 0.0,
    };
    let [start, end] = room.ends(wall);
    let is_door = |opening: &&Opening| opening.wall == wall && opening.kind == OpeningKind::Door;
    let mut doors: Vec<_> = room.openings.iter().filter(is_door).collect();
    doors.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut runs = vec![];
    let mut from = start;
    for door in doors {
        runs.push([from, door.at - door.width / 2.0 - CASING / 2.0]);
        from = door.at + door.width / 2.0 + CASING / 2.0;
    }
    runs.push([from, end]);
    let mut parts = Vec::new();
    for [from, to] in runs {
        let mut bench = against(room, wall, f32::midpoint(from, to));
        let board = Vec3::new((to - from) / 2.0, SKIRTING, 0.45);
        bench.cut(WHITE, Vec3::Y * (SKIRTING - lower), board, 0.0);
        parts.append(&mut bench.parts);
    }
    let mut bench = against(room, wall, f32::midpoint(start, end));
    let moulding = Vec3::new((end - start) / 2.0, 1.0, 1.0);
    bench.cut(WHITE, Vec3::Y * (room.height - 1.0 - lower), moulding, 0.0);
    parts.append(&mut bench.parts);
    parts
}

/// A globe. Only a cord holds those that are in no lamp of the room.
fn lamp(track: &Track, room: &Interior, light: &Light) -> Vec<Part> {
    let at = light.position();
    let below = Vec3::Y * light.radius;
    let mut bench = Workbench::new(at - below, Quat::IDENTITY, 2.0 * light.radius);
    bench.ball(20, |_| Stuff::Glow(light.tint));
    let is_in = |lamp: &track::Object| {
        lamp.kind == ObjectKind::Lamp && lamp.at.distance(at.xz()) < lamp.radius()
    };
    if !track.objects().iter().any(is_in) {
        let mut cord = Workbench::new(at, Quat::IDENTITY, 1.0);
        let long = room.ceiling() - at.y;
        let radius = light.radius;
        let socket = [(0.5 * radius, 0.8 * radius), (0.35 * radius, 1.8 * radius)];
        cord.spin(Stuff::Brass, 12, UPRIGHT, socket);
        cord.spin(Stuff::Tea, 6, UPRIGHT, [(0.12, radius), (0.12, long)]);
        bench.parts.append(&mut cord.parts);
    }
    bench.parts
}

/// What makes each tunnel a long carton: flaps, tape and a label.
pub fn cartons(track: &Track) -> Vec<Part> {
    track
        .tunnels()
        .iter()
        .flat_map(|tunnel| {
            let road: Vec<_> = track
                .stretch(tunnel.way, tunnel.from, tunnel.to)
                .copied()
                .collect();
            let mut parts = Vec::new();
            for piece in stepped(pieces(&road)) {
                let up = piece.turn * Vec3::Y;
                let half = Vec3::new(1.1, SLAB / 2.0 + 0.08, piece.half.z + 0.01);
                parts.push(Part {
                    form: Form::Straight(Solid {
                        centre: piece.centre + up * (HEADROOM + SLAB),
                        half,
                        ..piece
                    }),
                    stuff: Stuff::Tape,
                });
            }
            let ends = [(road.first(), -1.0, 0.0), (road.last(), 1.0, 0.25)];
            for (end, way, more) in ends {
                parts.extend(end.into_iter().flat_map(|end| flaps(end, way, more)));
            }
            parts.extend(road.get(road.len() / 2).into_iter().flat_map(label));
            parts
        })
        .collect()
}

/// Four of them, open wider by `more`. The one below is flat under the road.
fn flaps(end: &Sample, way: f32, more: f32) -> Vec<Part> {
    const LONG: f32 = 2.6;
    let out = end.forward * way;
    let turn = Quat::from_mat3(&glam::Mat3::from_cols(-end.right * way, end.up(), out));
    let mut bench = Workbench::new(end.position, turn, 1.0);
    let half = end.half_width + VERGE + TUNNEL_SIDE;
    let top = HEADROOM + SLAB / 2.0;
    let slope = 0.5 + more;
    let (sin, cos) = slope.sin_cos();
    let middle = Vec3::new(0.0, top + sin * LONG, cos * LONG);
    bench.lean(
        Stuff::Cardboard,
        middle,
        Vec3::new(half, 0.15, LONG),
        Quat::from_rotation_x(-slope),
    );
    for (side, slope) in [(-1.0, 0.7 - more), (1.0, 0.9 + more)] {
        let (sin, cos) = f32::sin_cos(slope);
        let hinge = half - TUNNEL_SIDE / 2.0;
        let middle = Vec3::new(side * (hinge + sin * LONG), HEADROOM / 2.0, cos * LONG);
        bench.lean(
            Stuff::Cardboard,
            middle,
            Vec3::new(0.15, HEADROOM / 2.0, LONG),
            Quat::from_rotation_y(side * slope),
        );
    }
    bench.parts
}

/// On both outer sides.
fn label(middle: &Sample) -> Vec<Part> {
    let forward = Vec3::new(middle.forward.x, 0.0, middle.forward.z).normalize_or(Vec3::Z);
    let turn = Quat::from_rotation_y(forward.x.atan2(forward.z));
    let mut bench = Workbench::new(middle.position, turn, 1.0);
    let half = middle.half_width + VERGE + TUNNEL_SIDE + 0.04;
    for side in [-1.0, 1.0] {
        let at = Vec3::new(side * (half - 0.2), HEADROOM * 0.55, side * 3.0);
        bench.cut(Stuff::Paper, at, Vec3::new(0.2, 1.7, 3.2), 0.0);
        for (n, wide) in [2.4, 1.7, 2.1].into_iter().enumerate() {
            let line = at + Vec3::new(side * 0.02, 0.9 - 0.8 * n as f32, side * (wide - 2.6));
            bench.cut(Stuff::Tea, line, Vec3::new(0.2, 0.17, wide), 0.0);
        }
    }
    bench.parts
}

/// The boxes that hide the ends of a room from the eye and send sounds back.
pub(crate) fn shell(room: &Interior) -> [Solid; 5] {
    const THICK: f32 = 2.0;
    let (from, to) = (Vec2::from(room.from), Vec2::from(room.to));
    let (middle, half) = ((from + to) / 2.0, (to - from) / 2.0);
    let solid = |centre: Vec3, half: Vec3| Solid {
        centre,
        half,
        turn: Quat::IDENTITY,
    };
    let [north, east, south, west] = RoomSide::ALL.map(|side| {
        let out = -side.inwards();
        let across = out.abs() * THICK + (Vec2::ONE - out.abs()) * (half + 2.0 * THICK);
        let at = middle + out * (half + THICK);
        solid(
            Vec3::new(at.x, FLOOR + room.height / 2.0, at.y),
            Vec3::new(across.x, room.height / 2.0, across.y),
        )
    });
    let ceiling = solid(
        Vec3::new(middle.x, room.ceiling() + THICK, middle.y),
        Vec3::new(half.x + 2.0 * THICK, THICK, half.y + 2.0 * THICK),
    );
    [north, east, south, west, ceiling]
}
