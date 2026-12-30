//! What the scenery is made of, once for the eye, the ear and the cameras.

use glam::{Mat3, Quat, Vec3, Vec3Swizzles};
use sound::Solid;
use track::{Casing, HEADROOM, Masonry, Sample, TUNNEL_SIDE, Track, VERGE};

mod fittings;
mod funfair;
mod objects;
mod storeys;

pub use fittings::{casings, fittings};
pub use objects::{Form, Part, Stuff, Turned, facing, parts, pile};
pub use storeys::storeys;
pub use track::{FLOOR, SLAB};

/// Samples of a road that one solid covers. They are half a metre apart.
const PIECE: usize = 8;

/// How far each solid of a road or a wall goes into the next one. Straight ones would only touch, and a
/// sound could pass between them.
const SEAM: f32 = 0.005;
const STEP: f32 = 0.05;

/// What a solid stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Tunnel(Casing),
    Wall(Masonry),
}

pub struct Block {
    pub solid: Solid,
    pub kind: Kind,
}

/// Everything built beside the road or over it.
pub fn blocks(track: &Track) -> impl Iterator<Item = Block> {
    tunnels(track).chain(walls(track))
}

fn tunnels(track: &Track) -> impl Iterator<Item = Block> {
    track.tunnels().iter().flat_map(|tunnel| {
        let road: Vec<_> = track
            .stretch(tunnel.way, tunnel.from, tunnel.to)
            .copied()
            .collect();
        let edge = |s: &Sample| s.half_width + VERGE;
        let mut solids: Vec<_> = stepped(pieces(&road))
            .map(|piece| {
                let up = piece.turn * Vec3::Y;
                Solid {
                    centre: piece.centre + up * (HEADROOM + SLAB),
                    half: piece.half.with_x(piece.half.x + TUNNEL_SIDE / 2.0),
                    ..piece
                }
            })
            .collect();
        for side in [-1.0, 1.0] {
            let middle = |s: &Sample| s.across(side * (edge(s) + TUNNEL_SIDE / 2.0));
            // Just below the outer edge of the roof, which leans with the road.
            let top = |s: &Sample| middle(s).y + HEADROOM + SLAB - STEP;
            solids.extend(upright(&road, TUNNEL_SIDE, middle, top, |_, _| FLOOR));
        }
        solids.into_iter().map(move |solid| Block {
            solid,
            kind: Kind::Tunnel(tunnel.casing),
        })
    })
}

fn walls(track: &Track) -> impl Iterator<Item = Block> {
    track.walls().iter().flat_map(|wall| {
        let road: Vec<_> = track
            .stretch(wall.way, wall.from, wall.to)
            .copied()
            .collect();
        let middle = |s: &Sample| wall.beside(s);
        let top = |s: &Sample| s.position.y + wall.height;
        let foot = |at: Vec3, road: f32| track.footing(at.xz(), road);
        let solids: Vec<_> = upright(&road, wall.thickness, middle, top, foot).collect();
        solids.into_iter().map(|solid| Block {
            solid,
            kind: Kind::Wall(wall.made_of),
        })
    })
}

/// Those that follow each other overlap in a turn. A little step between them keeps their tops apart.
fn stepped(pieces: impl Iterator<Item = Solid>) -> impl Iterator<Item = Solid> {
    pieces.enumerate().map(|(n, piece)| {
        let up = piece.turn * Vec3::Y * STEP * (n % 2) as f32;
        Solid {
            centre: piece.centre + up,
            ..piece
        }
    })
}

/// A wall straight up along a line beside the road, from what `foot` says is under it.
fn upright(
    road: &[Sample],
    thickness: f32,
    middle: impl Fn(&Sample) -> Vec3,
    top: impl Fn(&Sample) -> f32,
    foot: impl Fn(Vec3, f32) -> f32,
) -> impl Iterator<Item = Solid> {
    let walls = runs(road).map(move |run| {
        let ends = [run[0], run[run.len() - 1]];
        let [from, to] = ends.map(|s| middle(&s).with_y(0.0));
        let along = to - from;
        // In a turn, straight pieces would leave a gap on the outside.
        let turn = ends[0].forward.angle_between(ends[1].forward);
        let more = thickness / 2.0 * (turn / 2.0).tan();
        let middle = (from + to) / 2.0;
        let foot = foot(middle, ends[0].position.y.min(ends[1].position.y));
        let height = ends.iter().map(&top).fold(f32::MIN, f32::max) - foot;
        Solid {
            centre: middle + Vec3::Y * (foot + height / 2.0),
            half: Vec3::new(
                thickness / 2.0,
                height / 2.0,
                along.length() / 2.0 + more + SEAM,
            ),
            turn: Quat::from_rotation_y(along.x.atan2(along.z)),
        }
    });
    stepped(walls)
}

/// Everything a sound meets.
pub fn solids(track: &Track) -> Vec<Solid> {
    let closing = track.closing();
    let strips = track.strips().map(|strip| strip.samples);
    let ends = closing.iter().map(|ends| ends.as_slice());
    let roads = strips.chain(ends).flat_map(pieces);
    let floor = Solid {
        centre: Vec3::Y * (FLOOR - 1.0),
        half: Vec3::new(5000.0, 1.0, 5000.0),
        turn: Quat::IDENTITY,
    };
    let blocks = blocks(track).map(|block| block.solid);
    let props = track.props().iter().flat_map(pile);
    let objects = track.objects().iter().flat_map(parts);
    let built = casings(track).into_iter().chain(storeys(track));
    let objects = objects.chain(props).chain(built);
    let room = track.interior().map(fittings::shell);
    let objects: Vec<_> = objects
        .flat_map(|part| part.solids().collect::<Vec<_>>())
        .collect();
    let all = blocks
        .chain(objects)
        .chain(roads)
        .chain(room.into_iter().flatten());
    all.chain([floor]).collect()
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
            half: Vec3::new(
                half_width,
                SLAB / 2.0,
                from.distance(to) / 2.0 + more + SEAM,
            ),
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
        let bare = HOUSE
            .replace(", cover = \"tunnel\"", "")
            .replace(", left = \"books\"", "")
            .replace(", left = \"shelf\"", "");
        [HOUSE, &bare].map(|source| Track::parse(source).unwrap())
    }

    /// A flat circle of 30 m around the origin, 8 m wide.
    fn ring(rest: &str) -> Track {
        let points: String = (0..24)
            .map(|i| {
                let (sin, cos) = (i as f32 * std::f32::consts::TAU / 24.0).sin_cos();
                let (x, z) = (30.0 * cos, 30.0 * sin);
                format!("{{ at = [{x}, 0, {z}], width = 8 }}, ")
            })
            .collect();
        Track::curved(&format!("theme = \"test\"\npoints = [{points}]\n{rest}")).unwrap()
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
                assert!((down - 1.0).abs() < 0.25, "{down} at {above}");
            }
        }
    }

    #[test]
    fn there_is_no_solid_road_in_a_jump_nor_beyond_a_stage() {
        let track = Track::parse(include_str!("../../../tracks/stairs.toml")).unwrap();
        let space = Space::new(solids(&track));
        let is_solid = |at: Vec3| space.hit(at + Vec3::Y, Vec3::NEG_Y, 3.0).is_some();
        let mut holes = 0;
        for distance in 1..track.length() as usize {
            let spot = Spot::from(distance as f32);
            let near = [-0.5, 0.0, 0.5].map(|by| track.has_ground((distance as f32 + by).into()));
            if near.iter().all(|has| *has == near[0]) {
                assert_eq!(is_solid(track.at(spot).position), near[0], "{distance}");
                holes += usize::from(!near[0]);
            }
        }
        assert!(holes > 50, "{holes}");
        let end = track.at(track.length());
        assert!(!is_solid(end.position + end.forward * 3.0));
    }

    #[test]
    fn a_piece_of_road_is_hardly_longer_than_its_samples() {
        let track = Track::parse(HOUSE).unwrap();
        let lengths = pieces(track.samples()).map(|piece| 2.0 * piece.half.z);
        let longest = lengths.fold(0.0, f32::max);
        assert!((4.0..7.5).contains(&longest), "{longest}");
    }

    #[test]
    fn a_sound_meets_the_floor_and_the_objects_on_it() {
        let source = "[[objects]]\nkind = \"reel\"\npaint = \"red\"\nat = [[300, 40, 0, 12]]";
        let bare = HOUSE.split("\n[room]").next().unwrap();
        let track = Track::parse(&format!("{bare}\n{source}")).unwrap();
        let space = Space::new(solids(&track));
        let fall = |x: f32, z: f32| {
            let hit = space.hit(Vec3::new(x, 50.0, z), Vec3::NEG_Y, 100.0);
            50.0 - hit.unwrap().away
        };
        assert_eq!(fall(900.0, 900.0), FLOOR);
        assert!((fall(300.0, 40.0) - FLOOR - 12.0).abs() < 1e-3);
    }

    #[test]
    fn a_tunnel_has_no_gap_and_encloses_who_drives_there() {
        let tracks = built_and_bare();
        let [track, _] = &tracks;
        let space = Space::new(solids(track));
        let tunnel = track.tunnels()[0];
        // Between the samples too, where two pieces meet.
        for step in 4..((tunnel.to - tunnel.from) * 4.0) as usize - 4 {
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
    fn the_roof_of_a_tunnel_rests_on_its_sides() {
        let [track, _] = built_and_bare();
        let is_roof = |block: &Block| block.solid.half.y < 1.0;
        let roofs: Vec<_> = tunnels(&track).filter(is_roof).collect();
        assert!(!roofs.is_empty());
        let mut near = Spot::from(track.tunnels()[0].from);
        for Block { solid, .. } in roofs {
            near = track.place(solid.centre, near).spot();
            let to_the_middle_of_a_side = track.at(near).half_width + VERGE + TUNNEL_SIDE / 2.0;
            assert!((solid.half.x - to_the_middle_of_a_side).abs() < 0.2);
        }
    }

    #[test]
    fn the_sides_of_a_tunnel_reach_the_top_of_its_roof() {
        let track = ring("[[tunnels]]\nfrom = 20\nto = 60\n");
        let top = |solid: &Solid| solid.centre.y + solid.half.y;
        let end = track.at(track.tunnels()[0].to).position;
        let near = |block: &Block| block.solid.centre.xz().distance(end.xz()) < 11.0;
        let last: Vec<_> = tunnels(&track).filter(near).collect();
        assert!(last.len() >= 3);
        for Block { solid, .. } in last {
            let above = top(&solid) - end.y - HEADROOM - SLAB;
            // The sides stay below the roof, or they would show through it.
            let highest = if solid.half.y > 1.0 { 1e-3 } else { 0.1 };
            assert!((-0.1..highest).contains(&above), "{solid:?} {above}");
        }
    }

    #[test]
    fn the_tops_of_a_wall_follow_the_road_a_little_step_apart() {
        let track = ring("[[walls]]\nfrom = 20\nto = 60\noffset = 6\nthickness = 3\nheight = 8\n");
        let road = track.at(40.0).position.y;
        let tops: Vec<_> = walls(&track)
            .map(|block| block.solid.centre.y + block.solid.half.y - road)
            .collect();
        assert!(tops.len() > 5);
        assert!(
            tops.iter().all(|top| (7.99..8.06).contains(top)),
            "{tops:?}"
        );
        let steps = tops.windows(2).map(|pair| (pair[1] - pair[0]).abs());
        assert!(steps.into_iter().all(|step| (step - STEP).abs() < 1e-3));
    }

    #[test]
    fn the_pieces_of_a_wall_meet_on_the_outside_of_a_turn() {
        let track = ring("[[walls]]\nfrom = 20\nto = 60\noffset = 6\nthickness = 3\nheight = 8\n");
        let pieces: Vec<_> = walls(&track).map(|block| block.solid).collect();
        assert!(pieces.len() > 5);
        for pair in pieces[..pieces.len() - 1].windows(2) {
            let apart = [-1.0, 1.0].map(|side| {
                let corner = |solid: &Solid, end: f32| {
                    let half = solid.half * Vec3::new(side, 0.0, end);
                    (solid.centre + solid.turn * half).xz()
                };
                corner(&pair[0], 1.0).distance(corner(&pair[1], -1.0))
            });
            // The turn goes around the origin.
            let solid = &pair[0];
            let is_right_outside = (solid.turn * Vec3::X).dot(solid.centre) > 0.0;
            let outside = apart[usize::from(is_right_outside)];
            assert!(outside < 0.03, "{apart:?}");
        }
    }

    #[test]
    fn a_straight_wall_has_no_slit() {
        let [track, _] = built_and_bare();
        let is_on_fork = |wall: &&track::Wall| wall.way != Way::Lap;
        let wall = track.walls().iter().find(is_on_fork).unwrap();
        let ends = [wall.from, wall.to].map(|distance| {
            let way = wall.way;
            wall.beside(&track.at(Spot { distance, way }))
        });
        let pieces: Vec<_> = walls(&track)
            .map(|block| block.solid)
            .filter(|s| (s.centre.x - ends[0].x).abs() < 0.1)
            .collect();
        assert!(pieces.len() > 5);
        for pair in pieces.windows(2) {
            let apart = pair[0].centre.xz().distance(pair[1].centre.xz());
            assert!(pair[0].half.z + pair[1].half.z > apart + 0.005);
        }
    }

    #[test]
    fn the_wall_between_two_roads_hides_a_rival_on_the_other() {
        let rival = Spot {
            distance: 497.0,
            way: Way::Fork(0),
        };
        let [built, bare] =
            built_and_bare().map(|track| heard(&track, 497.0.into(), rival).through[0]);
        assert!(built < 0.05 && bare > 0.95, "{built} {bare}");
    }

    #[test]
    fn the_wall_of_the_turn_sends_an_echo_from_its_side() {
        let [built, bare] = built_and_bare().map(|track| {
            let around = heard(&track, 323.0.into(), 323.0.into()).views[0];
            around.echoes.map(|echo| echo.level)
        });
        assert!(built[0] > 2.0 * built[1], "{built:?}");
        assert!(built[0] > bare[0] + 0.05, "{built:?} {bare:?}");
    }
}
