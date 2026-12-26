//! What the scenery is made of, once for the eye and for the ear.

use bevy::prelude::*;
use sound::Solid;
use track::{Sample, TUNNEL_SIDE, Track, VERGE};

/// The height of the floor of the house.
pub(crate) const FLOOR: f32 = -7.0;
/// How thick a road is.
pub(crate) const SLAB: f32 = 0.6;
/// Between the road of a tunnel and its roof. The camera is 2.5 m above the kart.
const HEADROOM: f32 = 6.0;

/// Samples of a road that one solid covers. They are half a metre apart.
const PIECE: usize = 8;

pub(crate) struct Block {
    pub(crate) solid: Solid,
    pub(crate) paint: Color,
}

/// Large toys on the floor, which give the eye something to measure speed against.
fn toys(track: &Track) -> impl Iterator<Item = Block> {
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

/// Everything that stands beside the road or over it.
pub(crate) fn blocks(track: &Track) -> impl Iterator<Item = Block> {
    let built: Vec<_> = tunnels(track).chain(walls(track)).collect();
    let toys: Vec<_> = toys(track)
        .filter(|toy| {
            !built
                .iter()
                .any(|block| are_close(&toy.solid, &block.solid))
        })
        .collect();
    toys.into_iter().chain(built)
}

/// Whether the circles around two solids meet, seen from above.
fn are_close(a: &Solid, b: &Solid) -> bool {
    let reach = |solid: &Solid| solid.half.xz().length();
    a.centre.xz().distance(b.centre.xz()) < reach(a) + reach(b)
}

/// The lap between two distances, both included.
fn stretch(track: &Track, from: f32, to: f32) -> Vec<Sample> {
    let steps = ((to - from) * 2.0).ceil().max(1.0);
    (0..=steps as usize)
        .map(|step| track.at(from + (to - from) * step as f32 / steps))
        .collect()
}

fn tunnels(track: &Track) -> impl Iterator<Item = Block> {
    const PAINT: Color = Color::srgb(0.62, 0.6, 0.66);
    track.tunnels().iter().flat_map(|tunnel| {
        let road = stretch(track, tunnel.from, tunnel.to);
        let edge = |s: &Sample| s.half_width + VERGE;
        let mut solids: Vec<_> = pieces(&road)
            .map(|piece| {
                let up = piece.turn * Vec3::Y;
                Solid {
                    centre: piece.centre + up * (HEADROOM + SLAB),
                    half: piece.half + Vec3::X * TUNNEL_SIDE / 2.0,
                    ..piece
                }
            })
            .collect();
        for side in [-1.0, 1.0] {
            let middle = |s: &Sample| s.across(side * (edge(s) + TUNNEL_SIDE / 2.0));
            // As high as the outer edge of the roof, which leans with the road.
            let top = |s: &Sample| middle(s).y + HEADROOM + SLAB;
            solids.extend(upright(&road, TUNNEL_SIDE, middle, top));
        }
        solids.into_iter().map(|solid| Block {
            solid,
            paint: PAINT,
        })
    })
}

fn walls(track: &Track) -> impl Iterator<Item = Block> {
    const PAINT: Color = Color::srgb(0.7, 0.52, 0.44);
    track.walls().iter().flat_map(|wall| {
        let road = stretch(track, wall.from, wall.to);
        let middle = |s: &Sample| s.across(wall.offset);
        let top = |s: &Sample| s.position.y + wall.height;
        let solids: Vec<_> = upright(&road, wall.thickness, middle, top).collect();
        solids.into_iter().map(|solid| Block {
            solid,
            paint: PAINT,
        })
    })
}

/// A wall from the floor, straight up, along a line beside the road.
fn upright(
    road: &[Sample],
    thickness: f32,
    middle: impl Fn(&Sample) -> Vec3,
    top: impl Fn(&Sample) -> f32,
) -> impl Iterator<Item = Solid> {
    runs(road).map(move |run| {
        let ends = [run[0], run[run.len() - 1]];
        let [from, to] = ends.map(|s| middle(&s).with_y(0.0));
        let along = to - from;
        // In a turn, straight pieces would leave a gap on the outside.
        let turn = ends[0].forward.angle_between(ends[1].forward);
        let more = thickness / 2.0 * (turn / 2.0).tan();
        let height = ends.iter().map(&top).fold(f32::MIN, f32::max) - FLOOR;
        Solid {
            centre: (from + to) / 2.0 + Vec3::Y * (FLOOR + height / 2.0),
            half: Vec3::new(thickness / 2.0, height / 2.0, along.length() / 2.0 + more),
            turn: Quat::from_rotation_y(along.x.atan2(along.z)),
        }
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

/// Short enough to be drawn straight. Each one ends where the next one starts.
fn runs(road: &[Sample]) -> impl Iterator<Item = &[Sample]> {
    let run = |start: usize| &road[start..(start + PIECE + 1).min(road.len())];
    let runs = (0..road.len()).step_by(PIECE).map(run);
    runs.filter(|run| run.len() > 1)
}

fn pieces(road: &[Sample]) -> impl Iterator<Item = Solid> {
    runs(road).map(|piece| {
        let (from, to) = (&piece[0], &piece[piece.len() - 1]);
        let middle = &piece[piece.len() / 2];
        let half_width = middle.half_width + VERGE;
        // In a turn, straight pieces would leave a gap on the outside.
        let turn = from.forward.angle_between(to.forward);
        let more = half_width * (turn / 2.0).tan();
        let (from, to) = (from.position, to.position);
        let along = (to - from).normalize_or(middle.forward);
        let right = middle.right.reject_from(along).normalize();
        let up = right.cross(along);
        Solid {
            centre: (from + to) / 2.0 - up * SLAB / 2.0,
            half: Vec3::new(half_width, SLAB / 2.0, from.distance(to) / 2.0 + more),
            turn: Quat::from_mat3(&Mat3::from_cols(right, up, -along)),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sound::{Acoustics, KARTS, Listener, Space, Whereabouts};
    use track::{Spot, Way};

    const HOUSE: &str = include_str!("../../../tracks/house.toml");

    /// The house track, then the same roads with nothing built on them.
    fn built_and_bare() -> [Track; 2] {
        let bare = HOUSE.split("[[tunnels]]").next().unwrap();
        [HOUSE, bare].map(|source| Track::parse(source).unwrap())
    }

    /// What a player hears of a rival.
    fn heard(track: &Track, player: Spot, rival: Spot) -> Acoustics {
        let above = Vec3::Y * 0.8;
        let road = track.at(player);
        let listener = Listener {
            at: road.position + above,
            right: road.right,
        };
        let mut karts = [None; KARTS];
        karts[0] = Some((0, track.at(rival).position + above));
        let now = Whereabouts {
            listeners: vec![listener],
            karts,
        };
        Acoustics::of(&Space::new(solids(track)), &now)
    }

    #[test]
    fn the_solid_road_is_where_the_karts_drive() {
        let track = Track::parse(HOUSE).unwrap();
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
        let track = Track::parse(HOUSE).unwrap();
        let lengths = pieces(track.samples()).map(|piece| 2.0 * piece.half.z);
        let longest = lengths.fold(0.0, f32::max);
        assert!((4.0..7.5).contains(&longest), "{longest}");
    }

    #[test]
    fn the_toys_stand_on_the_floor_beside_the_road() {
        let [_, track] = built_and_bare();
        let toys: Vec<_> = toys(&track).collect();
        assert!(toys.len() > 5);
        let space = Space::new(solids(&track));
        let floor = space.hit(Vec3::new(900.0, 3.0, 900.0), Vec3::NEG_Y, 50.0);
        assert_eq!(floor.unwrap().away, 3.0 - FLOOR);
        for Block { solid, .. } in toys {
            assert!((solid.centre.y - solid.half.y - FLOOR).abs() < 1e-4);
            let above = solid.centre + Vec3::Y * 50.0;
            let top = space.hit(above, Vec3::NEG_Y, 100.0).unwrap();
            assert!((top.away - 50.0 + solid.half.y).abs() < 1e-3);
        }
    }

    #[test]
    fn a_tunnel_has_no_gap_and_encloses_who_drives_there() {
        let tracks = built_and_bare();
        let [track, _] = &tracks;
        let space = Space::new(solids(track));
        let tunnel = track.tunnels()[0];
        // Between the samples too, where two pieces meet.
        for step in 1..((tunnel.to - tunnel.from) * 4.0) as usize {
            let road = track.at(tunnel.from + step as f32 / 4.0);
            let at = road.position + road.up();
            let away = |way| space.hit(at, way, 30.0).map_or(30.0, |hit| hit.away);
            assert!((away(road.up()) - HEADROOM + 1.0).abs() < 0.2, "{at}");
            for side in [road.right, -road.right] {
                let beside = away(side) - road.half_width - VERGE;
                assert!(beside.abs() < 0.3, "{beside} at {at}");
            }
        }
        let middle = f32::midpoint(tunnel.from, tunnel.to);
        let [built, bare] =
            tracks.map(|track| heard(&track, middle.into(), middle.into()).views[0].closed);
        assert!(built > 0.7 && bare < 0.05, "{built} {bare}");
    }

    #[test]
    fn the_wall_between_two_roads_hides_a_rival_on_the_other() {
        let rival = Spot {
            distance: 476.0,
            way: Way::Fork(0),
        };
        let [built, bare] =
            built_and_bare().map(|track| heard(&track, 476.0.into(), rival).through[0]);
        assert!(built < 0.05 && bare > 0.95, "{built} {bare}");
    }

    #[test]
    fn the_wall_of_the_turn_sends_an_echo_from_its_side() {
        let [built, bare] = built_and_bare().map(|track| {
            let around = heard(&track, 606.0.into(), 606.0.into()).views[0];
            around.echoes.map(|echo| echo.level)
        });
        assert!(built[0] > 2.0 * built[1], "{built:?}");
        assert!(built[0] > bare[0] + 0.05, "{built:?} {bare:?}");
    }

    #[test]
    fn no_toy_touches_what_is_built() {
        let [track, _] = built_and_bare();
        let built = tunnels(&track).chain(walls(&track)).count();
        let kept = blocks(&track).count() - built;
        assert!((1..toys(&track).count()).contains(&kept), "{kept}");
    }
}
