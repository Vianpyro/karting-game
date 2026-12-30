//! The room of the house around a track. It casts no shadow, or the sun would never come in.

use bevy::prelude::*;
use shapes::FLOOR;
use track::{Interior, RoomSide};

use super::Quads;
use crate::dress::{Coat, Dress};
use crate::matter::Matter;

/// Of a stripe of the wallpaper.
const STRIPE: f32 = 7.0;
/// Between two corners of a wall, which is far from most of what darkens it.
const PATCH: f32 = 4.0;

pub(super) fn walls(room: &Interior, dress: &Dress) -> Mesh {
    let mut quads = Quads::default();
    let paint = dress.paints[room.paper as usize];
    let paper = [0.62, 0.72].map(|share| (paint.mix(&dress.wall.0, share), Matter::Plaster));
    for wall in RoomSide::ALL {
        let [start, end] = room.ends(wall);
        let (out, across) = (wall.inwards(), room.place(wall));
        // Seen from the room, from left to right.
        let along = out.perp();
        let corner = match wall {
            RoomSide::North | RoomSide::South => Vec2::new(start, across),
            RoomSide::East | RoomSide::West => Vec2::new(across, start),
        };
        let corner = if along.element_sum() > 0.0 {
            corner
        } else {
            corner - along * (end - start)
        };
        let count = ((end - start) / STRIPE).round().max(1.0);
        let wide = (end - start) / count;
        for n in 0..count as usize {
            let from = corner + along * wide * n as f32;
            let side = [flat(along) * wide, Vec3::Y * room.height];
            sheet(
                &mut quads,
                flat(from) + Vec3::Y * FLOOR,
                side,
                flat(out),
                paper[n % 2],
            );
        }
    }
    let [west, north] = room.from;
    let [east, south] = room.to;
    let sides = [Vec3::X * (east - west), Vec3::Z * (south - north)];
    let corner = Vec3::new(west, room.ceiling(), north);
    sheet(&mut quads, corner, sides, Vec3::NEG_Y, dress.ceiling);
    quads.mesh()
}

fn flat(at: Vec2) -> Vec3 {
    Vec3::new(at.x, 0.0, at.y)
}

/// The normal is on the side from which `sides` turn to the left.
fn sheet(quads: &mut Quads, corner: Vec3, sides: [Vec3; 2], normal: Vec3, coat: Coat) {
    let [columns, rows] = sides.map(|side| (side.length() / PATCH).ceil().max(1.0) as usize);
    for (x, y) in (0..columns).flat_map(|x| (0..rows).map(move |y| (x, y))) {
        let at = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)]
            .map(|(x, y)| Vec2::new(x as f32 / columns as f32, y as f32 / rows as f32));
        quads.add(
            at.map(|at| corner + sides[0] * at.x + sides[1] * at.y),
            [normal; 4],
            at.map(|at| at * Vec2::new(sides[0].length(), sides[1].length())),
            coat,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dress::dress;
    use crate::scenery::tests::check_faces;
    use crate::settings::Look;

    #[test]
    fn the_walls_are_seen_from_the_room_and_close_it() {
        let room = Interior {
            from: [-10.0, -20.0],
            to: [30.0, 50.0],
            height: 40.0,
            paper: track::Paint::Teal,
            openings: Vec::new(),
            lights: Vec::new(),
        };
        let mesh = walls(&room, &dress(Look::Workshop));
        check_faces(&mesh);
        let middle = Vec3::new(10.0, 0.0, 15.0);
        let half = Vec3::new(20.0, 40.0, 35.0);
        let mut area = 0.0;
        for quad in crate::sunlight::positions(&mesh).chunks(4) {
            let [a, b, c, d] = [0, 1, 2, 3].map(|i| Vec3::from_array(quad[i]));
            area += (b - a).cross(d - a).length();
            let outside = ((a + c) / 2.0 - middle).abs() - half;
            assert!(outside.max_element() < 1e-3, "{a}");
        }
        let expected = 2.0 * (40.0 + 70.0) * 40.0 + 40.0 * 70.0;
        assert!((area - expected).abs() < 1.0, "{area}");
    }
}
