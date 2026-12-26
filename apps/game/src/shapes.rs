//! What the scenery is made of, once for the eye and for the ear.

use bevy::prelude::*;
use sound::Solid;
use track::{Sample, Track, VERGE};

/// The height of the floor of the house.
pub(crate) const FLOOR: f32 = -7.0;
/// How thick a road is.
pub(crate) const SLAB: f32 = 0.6;

/// Samples of a road that one solid covers. They are half a metre apart.
const PIECE: usize = 8;

pub(crate) struct Block {
    pub(crate) solid: Solid,
    pub(crate) paint: Color,
}

/// Large toys on the floor, which give the eye something to measure speed against.
pub(crate) fn blocks(track: &Track) -> impl Iterator<Item = Block> {
    const GAP: f32 = 24.0;
    const PAINTS: [Color; 4] = [
        Color::srgb(0.8, 0.55, 0.45),
        Color::srgb(0.5, 0.65, 0.75),
        Color::srgb(0.85, 0.75, 0.5),
        Color::srgb(0.55, 0.7, 0.55),
    ];
    (0..(track.length() / GAP) as usize).filter_map(|i| {
        let road = track.at(i as f32 * GAP);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let half = 2.0 + (i * 7 % 5) as f32 * 0.6;
        let height = 9.0 + (i * 5 % 7) as f32 * 1.6;
        let at = road.across(side * (road.half_width + VERGE + 4.0 + half));
        let room = track
            .samples()
            .iter()
            .chain(track.forks().flatten())
            .all(|s| s.position.xz().distance(at.xz()) > s.half_width + VERGE + half * 1.5);
        room.then(|| Block {
            solid: Solid {
                centre: Vec3::new(at.x, FLOOR + height / 2.0, at.z),
                half: Vec3::new(half, height / 2.0, half),
                turn: Quat::from_rotation_y(i as f32),
            },
            paint: PAINTS[i % PAINTS.len()],
        })
    })
}

/// Everything a sound meets.
pub(crate) fn solids(track: &Track) -> Vec<Solid> {
    let lap = track.samples();
    let end = [lap[lap.len() - 1], lap[0]];
    let roads = track.forks().chain([lap, &end]).flat_map(pieces);
    let floor = Solid {
        centre: Vec3::Y * (FLOOR - 1.0),
        half: Vec3::new(5000.0, 1.0, 5000.0),
        turn: Quat::IDENTITY,
    };
    let blocks = blocks(track).map(|block| block.solid);
    blocks.chain(roads).chain([floor]).collect()
}

fn pieces(road: &[Sample]) -> impl Iterator<Item = Solid> {
    (0..road.len()).step_by(PIECE).filter_map(|start| {
        // Each piece ends where the next one starts.
        let piece = &road[start..(start + PIECE + 1).min(road.len())];
        let [from, .., to] = piece else {
            return None;
        };
        let middle = &piece[piece.len() / 2];
        let half_width = middle.half_width + VERGE;
        // In a turn, straight pieces would leave a gap on the outside.
        let turn = from.forward.angle_between(to.forward);
        let more = half_width * (turn / 2.0).tan();
        let (from, to) = (from.position, to.position);
        let along = (to - from).normalize_or(middle.forward);
        let right = middle.right.reject_from(along).normalize();
        let up = right.cross(along);
        Some(Solid {
            centre: (from + to) / 2.0 - up * SLAB / 2.0,
            half: Vec3::new(half_width, SLAB / 2.0, from.distance(to) / 2.0 + more),
            turn: Quat::from_mat3(&Mat3::from_cols(right, up, -along)),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sound::Space;

    #[test]
    fn the_solid_road_is_where_the_karts_drive() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let space = Space::new(solids(&track));
        // Between the samples too, where two pieces meet.
        let between = (0..track.length() as usize).map(|metre| track.at(metre as f32 + 0.75));
        let forks = track.forks().flatten().copied();
        for sample in between.chain(forks) {
            for share in [-0.9, 0.0, 0.9] {
                let above = sample.across(share * sample.half_width) + Vec3::Y;
                let down = space
                    .hit(above, Vec3::NEG_Y, 3.0)
                    .map_or(9.0, |hit| hit.away);
                assert!((down - 1.0).abs() < 0.2, "{down} at {above}");
            }
        }
    }

    #[test]
    fn a_piece_of_road_is_hardly_longer_than_its_samples() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let lengths = pieces(track.samples()).map(|piece| 2.0 * piece.half.z);
        let longest = lengths.fold(0.0, f32::max);
        assert!((4.0..7.5).contains(&longest), "{longest}");
    }

    #[test]
    fn the_blocks_stand_on_the_floor_beside_the_road() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let blocks: Vec<_> = blocks(&track).collect();
        assert!(blocks.len() > 5);
        let space = Space::new(solids(&track));
        let floor = space.hit(Vec3::new(900.0, 3.0, 900.0), Vec3::NEG_Y, 50.0);
        assert_eq!(floor.unwrap().away, 3.0 - FLOOR);
        for Block { solid, .. } in blocks {
            assert!((solid.centre.y - solid.half.y - FLOOR).abs() < 1e-4);
            let above = solid.centre + Vec3::Y * 50.0;
            let top = space.hit(above, Vec3::NEG_Y, 100.0).unwrap();
            assert!((top.away - 50.0 + solid.half.y).abs() < 1e-3);
        }
    }
}
