//! What dresses a track: toys and furniture, what holds the roads, and the paint.

use std::f32::consts::TAU;

use bevy::prelude::*;
use shapes::{
    Block, FLOOR, Form, Kind, Part, Stuff, Turned, blocks, casings, facing, fittings, parts, pile,
    storeys,
};
use track::{Casing, Masonry, Paint, Stroke, Surface, Tint, Track, Way};

use super::{FORK, KERB, LINE, PATCH, Quads, cuboid};
use crate::dress::{BRASS, Coat, Dress, PAPER, TAPE, TEA};
use crate::matter::Matter;

/// Paint lies between these heights above its surface. The flat faces of a road that twists rise by up
/// to 2 cm, and the boost pads are higher.
const COATS: [f32; 2] = [0.024, 0.036];
/// Between the side of the road and the paint, which leaves the line there to be seen.
const EDGE: f32 = KERB + LINE + 0.4;
/// Between two corners of paint along a road, which bends.
const STEP: f32 = 0.5;
/// Between two corners of furniture.
const LARGE: f32 = 5.0;

/// Everything that is built or laid, but the roads.
pub(super) fn standing(track: &Track, dress: &Dress) -> impl Iterator<Item = Mesh> {
    let built = blocks(track).flat_map(|block| built(&block, dress));
    let objects = track.objects().iter().flat_map(parts);
    let piles = track.props().iter().flat_map(pile);
    let houses = casings(track).into_iter().chain(storeys(track));
    let parts = objects.chain(piles).chain(houses);
    built.chain(parts.map(|part| draw(&part, dress)))
}

/// What is fixed to the room.
pub(super) fn fixed(track: &Track, dress: &Dress) -> impl Iterator<Item = Mesh> {
    fittings(track).into_iter().map(|part| draw(&part, dress))
}

fn built(Block { solid, kind }: &Block, dress: &Dress) -> Vec<Mesh> {
    match kind {
        Kind::Tunnel(Casing::Carton) => vec![cuboid(solid, dress.tunnel, PATCH)],
        Kind::Tunnel(Casing::ShoeBox) => {
            vec![cuboid(solid, coat(Stuff::Card(Paint::Plum), dress), PATCH)]
        }
        Kind::Tunnel(Casing::Cupboard) => vec![cuboid(solid, dress.varnish, PATCH)],
        Kind::Wall(Masonry::Plaster) => vec![cuboid(solid, dress.wall, PATCH)],
        Kind::Wall(made_of) => facing(solid, *made_of)
            .iter()
            .map(|part| draw(part, dress))
            .collect(),
    }
}

fn draw(Part { form, stuff }: &Part, dress: &Dress) -> Mesh {
    match form {
        Form::Straight(solid) => cuboid(solid, coat(*stuff, dress), LARGE),
        Form::Turned(part) => turned(part, coat(*stuff, dress)),
    }
}

fn coat(stuff: Stuff, dress: &Dress) -> Coat {
    let color = |paint| dress.paints[paint as usize];
    match stuff {
        Stuff::Lacquer(paint) => (color(paint), Matter::Lacquer),
        Stuff::Ceramic(paint) => (color(paint), Matter::Ceramic),
        Stuff::Card(paint) => (color(paint), Matter::Card),
        Stuff::Thread(paint) => (color(paint), Matter::Felt),
        Stuff::Wood => dress.wood,
        Stuff::Varnish => dress.varnish,
        Stuff::Paper => (PAPER, Matter::Card),
        Stuff::Tea => (TEA, Matter::Ceramic),
        Stuff::Cardboard => dress.tunnel,
        Stuff::Tape => (TAPE, Matter::Plastic),
        Stuff::Leaf => (color(Paint::Green), Matter::Felt),
        Stuff::Brass => (BRASS, Matter::Metal),
        Stuff::Glass => dress.glass,
        Stuff::Glow(Tint::Warm) => dress.glow[0],
        Stuff::Glow(Tint::Cold) => dress.glow[1],
    }
}

fn turned(part: &Turned, coat: Coat) -> Mesh {
    /// Rounder than this, the faces are not seen.
    const FACETS: u32 = 8;
    let [bottom, top] = part.outline;
    let mut quads = Quads::default();
    let widest = bottom.x.max(top.x);
    // Small ones look round with less.
    let sides = part.sides.min(12 + (4.0 * widest) as u32);
    let angle = |side: f32| side / sides as f32 * TAU;
    let out = |side: f32| {
        let (sin, cos) = angle(side).sin_cos();
        Vec3::new(sin, 0.0, cos)
    };
    let slope = Vec2::new(top.y - bottom.y, bottom.x - top.x).normalize_or(Vec2::X);
    let normal = |side: f32| part.turn * (out(side) * slope.x + Vec3::Y * slope.y);
    let point = |side: f32, at: Vec2| part.foot + part.turn * (out(side) * at.x + Vec3::Y * at.y);
    let rows = (bottom.distance(top) / LARGE).ceil().max(1.0) as u32;
    let row = |n: u32| bottom.lerp(top, n as f32 / rows as f32);
    for side in 0..sides {
        let ends = [side as f32, (side + 1) as f32];
        let normals = if part.sides > FACETS {
            ends.map(normal)
        } else {
            [normal(ends[0] + 0.5); 2]
        };
        for n in 0..rows {
            let [low, high] = [row(n), row(n + 1)];
            let corners = [(0, low), (1, low), (1, high), (0, high)];
            quads.add(
                corners.map(|(end, at)| point(ends[end], at)),
                corners.map(|(end, _)| normals[end]),
                corners.map(|(end, at)| Vec2::new(angle(ends[end]) * widest, at.y)),
                coat,
            );
        }
        for (at, up) in [(bottom, -1.0), (top, 1.0)] {
            // Its two corners in the middle are the same.
            let middle = at.with_x(0.0);
            let mut corners = [
                (ends[0], middle),
                (ends[0], at),
                (ends[1], at),
                (ends[1], middle),
            ];
            if up < 0.0 {
                corners.reverse();
            }
            quads.add(
                corners.map(|(side, at)| point(side, at)),
                [part.turn * Vec3::Y * up; 4],
                corners.map(|(side, at)| (out(side) * at.x).xz()),
                coat,
            );
        }
    }
    quads.mesh()
}

/// All the paint of a track.
pub(super) fn paint(track: &Track, dress: &Dress) -> Mesh {
    let mut quads = Quads::default();
    let strokes = track.strokes();
    let layers = layers(strokes);
    let count = layers.iter().max().map_or(1, |top| top + 1);
    for (stroke, layer) in strokes.iter().zip(layers) {
        let share = layer as f32 / count as f32;
        let height = COATS[0].lerp(COATS[1], share);
        let (way, matter, sunk) = match stroke.on {
            Surface::Floor => (None, Matter::Lacquer, 0.0),
            Surface::Lap => (Some(Way::Lap), Matter::Felt, 0.0),
            Surface::Fork(fork) => (Some(Way::Fork(fork)), Matter::Felt, FORK.tarmac),
        };
        let on_surface = |at: Vec2| match way {
            None => Some((Vec3::new(at.x, FLOOR + height, at.y), Vec3::Y)),
            Some(way) => {
                let road = track.paved(way, at.x)?;
                let furthest = road.half_width - EDGE;
                let across = road.across(at.y.clamp(-furthest, furthest));
                Some((across + road.up() * (height - sunk), road.up()))
            }
        };
        let coat = (dress.paints[stroke.paint as usize], matter);
        let step = if way.is_some() { STEP } else { PATCH };
        let mut sheet = |[long, wide]: [f32; 2], at: &dyn Fn(f32, f32) -> Vec2| {
            let [rows, columns] = [long, wide].map(|side| (side / step).ceil().max(1.0) as u32);
            for (row, column) in (0..rows).flat_map(|r| (0..columns).map(move |c| (r, c))) {
                let on = [(0, 0), (0, 1), (1, 1), (1, 0)].map(|(r, c)| {
                    at(
                        (row + r) as f32 / rows as f32,
                        (column + c) as f32 / columns as f32,
                    )
                });
                if let [Some(a), Some(b), Some(c), Some(d)] = on.map(on_surface) {
                    let corners = [a, b, c, d];
                    quads.add(corners.map(|c| c.0), corners.map(|c| c.1), on, coat);
                }
            }
        };
        let half = stroke.width / 2.0;
        for pair in stroke.along.windows(2) {
            let [from, to] = [pair[0], pair[1]].map(Vec2::from);
            let ahead = (to - from).normalize_or(Vec2::X);
            let size = [from.distance(to), stroke.width];
            sheet(size, &|along, across| {
                from.lerp(to, along) + ahead.perp() * (2.0 * across - 1.0) * half
            });
        }
        for end in &stroke.along {
            let around = (TAU * half).max(12.0 * step);
            sheet([around, half], &|turn, out| {
                Vec2::from(*end) + Vec2::from_angle(-TAU * turn) * half * out
            });
        }
    }
    quads.mesh()
}

/// How many strokes lie under each one.
fn layers(strokes: &[Stroke]) -> Vec<usize> {
    let bounds: Vec<_> = strokes
        .iter()
        .map(|stroke| {
            let points = stroke.along.iter().copied().map(Vec2::from);
            Rect::from_corners(
                points.clone().fold(Vec2::INFINITY, Vec2::min),
                points.fold(Vec2::NEG_INFINITY, Vec2::max),
            )
            .inflate(stroke.width / 2.0)
        })
        .collect();
    let mut layers: Vec<usize> = Vec::with_capacity(strokes.len());
    for (i, stroke) in strokes.iter().enumerate() {
        let under = (0..i).filter(|before| {
            strokes[*before].on == stroke.on && !bounds[*before].intersect(bounds[i]).is_empty()
        });
        layers.push(under.map(|before| layers[before] + 1).max().unwrap_or(0));
    }
    layers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dress::dress;
    use crate::scenery::tests::check_faces;
    use crate::settings::Look;
    use crate::sunlight::positions;

    fn stairs(decor: &str) -> Track {
        let stairs = include_str!("../../../../tracks/stairs.toml");
        let bare = stairs.split("\n[[objects]]").next().unwrap();
        let bare = bare.split("\n[[strokes]]").next().unwrap();
        Track::parse(&format!("{bare}\n{decor}")).unwrap()
    }

    fn line(on: &str, paint: &str, along: &str) -> String {
        format!("[[strokes]]\non = \"{on}\"\npaint = \"{paint}\"\nwidth = 3\nalong = [{along}]\n")
    }

    #[test]
    fn each_face_of_the_decoration_faces_its_normal() {
        let all: String = track::ObjectKind::ALL
            .iter()
            .enumerate()
            .map(|(i, kind)| {
                let kind = format!("{kind:?}").to_lowercase();
                let x = 300 + 30 * i;
                format!("[[objects]]\nkind = \"{kind}\"\npaint = \"red\"\nat = [[{x}, 0, 30, 9]]\n")
            })
            .collect();
        let paint = line("floor", "blue", "[0, 0], [9, 4], [2, 30]")
            + &line("lap", "red", "[5, -3], [60, 3]");
        let track = stairs(&(all + &paint));
        let dress = dress(Look::Workshop);
        let all = standing(&track, &dress).chain(fixed(&track, &dress));
        all.for_each(|mesh| check_faces(&mesh));
        check_faces(&super::paint(&track, &dress));
    }

    #[test]
    fn paint_lies_on_the_road_between_its_lines_and_not_in_a_jump() {
        let length = stairs("").length();
        let track = stairs(&line("lap", "red", &format!("[0, -9], [{length}, 9]")));
        let mesh = paint(&track, &dress(Look::Workshop));
        let mut seen = 0;
        for quad in positions(&mesh).chunks(4).step_by(17) {
            let middle = quad.iter().copied().map(Vec3::from_array).sum::<Vec3>() / 4.0;
            let away = |i: &usize| track.samples()[*i].position.distance(middle);
            let closest = (0..track.samples().len()).min_by(|a, b| away(a).total_cmp(&away(b)));
            let share = closest.unwrap() as f32 / track.samples().len() as f32;
            let place = track.place(middle, share * track.length());
            seen += 1;
            assert!((0.01..0.04).contains(&place.height), "{place:?}");
            let half_width = track.at(place.spot()).half_width;
            assert!(place.offset.abs() < half_width - KERB - LINE, "{place:?}");
            let spot = place.spot();
            let is_beside = [-1.0, 1.0]
                .iter()
                .any(|by| track.has_ground((spot.distance + by).into()));
            assert!(is_beside, "{place:?}");
        }
        assert!(seen > 500, "{seen}");
    }

    #[test]
    fn a_stroke_covers_those_before_it() {
        let track = stairs(
            &[
                line("floor", "red", "[0, 0], [50, 0]"),
                line("floor", "red", "[100, 0], [150, 0]"),
                line("lap", "red", "[0, 0], [50, 0]"),
                line("floor", "blue", "[25, -20], [25, 20]"),
                line("floor", "green", "[20, 10], [130, 1]"),
            ]
            .concat(),
        );
        assert_eq!(layers(track.strokes()), [0, 0, 0, 1, 2]);
    }
}
