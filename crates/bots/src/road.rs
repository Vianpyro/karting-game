use glam::Vec3;
use input::DrivingMode;
use sim::{KART_RADIUS, Kart, KartId, Motion, Race};
use track::{Sample, Spot, Track, Way};

use crate::reflex::Sight;
use crate::style::Style;

/// How far ahead a bot aims, in seconds, and in metres when it is slow.
const AIM: f32 = 0.4;
const NEAREST_AIM: f32 = 6.0;
/// How far ahead a turn decides of a drift, in seconds.
const FORESIGHT: f32 = 0.7;
/// The speed is decided by the turns ahead, each measured over this many metres.
const TURN: f32 = 8.0;
const TURNS: usize = 4;
/// Share of the speed at which a kart takes off from a crest that a fast bot allows itself.
const CREST: f32 = 0.7;
/// How far aside a bot aims at most on its way to a jump, in metres.
const GENTLE: f32 = 0.7;
/// A kart in the air leans like the road when the sine between them is below this.
const LEVEL: f32 = 0.08;
/// Room kept between the centre of the kart and the side of the road.
const MARGIN: f32 = 1.3;
/// Another kart is avoided from this far.
const CAUTION: f32 = 14.0;
/// Or from this many seconds before reaching it, when that is further.
const WARNING: f32 = 1.3;
/// And from this far even if it is not slower.
const NEAR: f32 = 4.0;
/// Between the middles of two karts side by side. The widest measure 1.92 m over their wheels.
const ROOM: f32 = 2.7;

/// The road as the driver of a kart sees it.
pub(crate) struct Road<'a> {
    race: &'a Race,
    id: KartId,
    kart: &'a Kart,
    style: Style,
    speed: f32,
    /// Beside the kart, on the road that the bot chose.
    here: Sample,
}

impl<'a> Road<'a> {
    pub(crate) fn seen_from(race: &'a Race, id: KartId, kart: &'a Kart, style: Style) -> Self {
        Self {
            race,
            id,
            kart,
            style,
            speed: kart.body().speed().max(1.0),
            here: race.track().at(way_on(race.track(), kart, style, 0.0)),
        }
    }

    pub(crate) fn sight(&self) -> Sight {
        Sight {
            speed: self.speed,
            turn: self.turn_to_line(),
            bend: self.bend(),
            fastest: self.fastest(),
        }
    }

    fn turn_to_line(&self) -> f32 {
        let reach = (self.speed * AIM).max(NEAREST_AIM);
        let road = self.ahead(reach);
        let room = (road.half_width - MARGIN).max(0.0);
        let mut lane = self.beside_others(self.style.lane * room, room);
        if self.is_jumping() {
            // Going there at once would cost the speed that the jump takes.
            let here = across(self.kart, self.here);
            lane = lane.clamp(here - GENTLE, here + GENTLE).clamp(-room, room);
        }
        let aim = road.across(lane) - self.kart.body().position;
        // A drifting kart does not go where it faces.
        let heading = match self.kart.motion() {
            Motion::Drifting { .. } => self.kart.body().velocity,
            _ => self.kart.body().facing(),
        };
        2.0 * angle(heading, aim).sin() * self.speed / aim.length().max(1.0)
    }

    fn bend(&self) -> f32 {
        angle(
            self.here.forward,
            self.ahead(self.speed * FORESIGHT).forward,
        ) / FORESIGHT
    }

    fn fastest(&self) -> f32 {
        let tuning = self.race.tuning_of(self.id);
        let turning = self.race.turning(self.id, self.speed);
        let grip = turning.drift + turning.tighter / 2.0;
        let track = self.race.track();
        let mut from = self.here.forward;
        let mut sharpest = f32::EPSILON;
        let mut crest = f32::EPSILON;
        for turn in 1..=TURNS {
            let spot = way_on(track, self.kart, self.style, turn as f32 * TURN);
            let to = track.at(spot).forward;
            sharpest = sharpest.max(angle(from, to).abs() / TURN);
            // A jump is there to take off from.
            if track.has_ground(spot) {
                crest = crest.max((from.y.asin() - to.y.asin()) / TURN);
            }
            from = to;
        }
        let top = match self.style.driving {
            DrivingMode::Automatic => tuning.top_speed,
            // Going round another kart takes a steady hand.
            DrivingMode::Manual if self.to_avoid().next().is_some() => tuning.top_speed,
            DrivingMode::Manual => {
                let flies = (tuning.gravity / crest).sqrt();
                tuning.open_speed.min(CREST * flies)
            }
        };
        // What tips the kart grows with the square of its speed.
        let upright = (turning.upright * self.speed / sharpest).sqrt();
        let pace = if self.is_jumping() {
            1.0
        } else {
            self.style.pace
        };
        (grip / sharpest).min(upright).min(top * pace)
    }

    fn is_jumping(&self) -> bool {
        let spot = self.kart.progress().spot();
        self.race.track().is_run_up(spot)
    }

    /// Whether a kart in the air turns away from the slope that it will land on, or already follows it.
    pub(crate) fn is_balanced_by_braking(&self) -> bool {
        let body = self.kart.body();
        let up = body.orientation * Vec3::Y;
        let lean = up.cross(self.ahead(self.speed * AIM).up());
        lean.length() < LEVEL || body.spin.dot(lean) < 0.0
    }

    fn ahead(&self, metres: f32) -> Sample {
        let track = self.race.track();
        track.at(way_on(track, self.kart, self.style, metres))
    }

    /// How far ahead and across the road the karts and the bricks to avoid are.
    fn to_avoid(&self) -> impl Iterator<Item = (f32, f32)> {
        let me = self.kart.body();
        let track = self.race.track();
        let bricks = self.race.karts().filter_map(|(_, kart)| kart.bag.brick);
        let bricks = bricks.filter_map(move |brick| {
            let ahead = (brick.position(track, 0.0) - me.position).dot(me.facing());
            is_close(ahead, self.speed).then_some((ahead, brick.offset))
        });
        let others = self.race.karts().filter(|(id, _)| *id != self.id);
        let karts = others.filter_map(move |(_, other)| {
            let ahead = (other.body().position - me.position).dot(me.facing());
            let closing = self.speed - other.body().speed();
            is_close(ahead, closing).then(|| {
                let road = track.at(other.progress().spot());
                (ahead, across(other, road))
            })
        });
        karts.chain(bricks)
    }

    /// Its lane, or a free one beside the kart that is on it.
    fn beside_others(&self, lane: f32, room: f32) -> f32 {
        free_lane(lane, across(self.kart, self.here), room, self.to_avoid())
    }
}

fn across(kart: &Kart, road: Sample) -> f32 {
    (kart.body().position - road.position).dot(road.right)
}

/// Whether a kart this far ahead has to be avoided, `closing` being how fast it gets closer.
fn is_close(ahead: f32, closing: f32) -> bool {
    (-KART_RADIUS..NEAR).contains(&ahead)
        || (NEAR..CAUTION.max(closing * WARNING)).contains(&ahead) && closing > 0.0
}

/// The lane to take on a road with this much room on each side. `others` are the distances ahead
/// and across of the karts to avoid, and `mine` is where the kart is now.
fn free_lane(lane: f32, mine: f32, room: f32, others: impl Iterator<Item = (f32, f32)>) -> f32 {
    let first = others
        .filter(|(_, theirs)| (theirs - lane).abs() < ROOM)
        .min_by(|(a, _), (b, _)| a.total_cmp(b));
    let Some((_, theirs)) = first else {
        return lane;
    };
    [theirs - ROOM, theirs + ROOM]
        .into_iter()
        .filter(|beside| beside.abs() <= room)
        .min_by(|a, b| (a - mine).abs().total_cmp(&(b - mine).abs()))
        .unwrap_or(lane)
}

/// The spot this far ahead, on the road that the bot chose.
fn way_on(track: &Track, kart: &Kart, style: Style, metres: f32) -> Spot {
    let here = kart.progress();
    let distance = here.distance + metres;
    let along = |from: f32| (distance - from).rem_euclid(track.length());
    let way = track.openings().find_map(|(way, [leaves, joins])| {
        let Way::Fork(fork) = way else { return None };
        let (start, end) = (*leaves.start(), *joins.end());
        let can_take = here.way == way
            || here.way == Way::Lap
                && style.takes(fork, here.laps)
                && along(start) <= metres + leaves.end() - start;
        (can_take && along(start) < end - start).then_some(way)
    });
    Spot {
        distance,
        way: way.unwrap_or_default(),
    }
}

/// From one direction to another seen from above, positive to the right.
fn angle(from: Vec3, to: Vec3) -> f32 {
    (from.x * to.z - from.z * to.x).atan2(from.x * to.x + from.z * to.z)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::f32::consts::TAU;
    use std::sync::Arc;

    use input::{Button, DriveInput, Pedal, Steer};
    use sim::{GridSize, Tuning};

    use crate::style::Styles;

    use super::*;

    const RADIUS: f32 = 50.0;
    const HALF_WIDTH: f32 = 7.0;
    /// Leaves the ring outwards, and comes back 100 m further.
    const FORK: &str = r"
[[forks]]
leaves = 60
joins = 160
points = [{ at = [-16, 0, 78], width = 8 }, { at = [-46, 0, 66], width = 8 }]
";

    /// A flat ring that turns to the right.
    fn ring(karts: usize, extra: &str) -> Race {
        let points: String = (0..48)
            .map(|i| {
                let (z, x) = (i as f32 / 48.0 * TAU).sin_cos();
                let (x, z) = (RADIUS * x, RADIUS * z);
                format!("{{ at = [{x}, 0, {z}], width = {} }},", 2.0 * HALF_WIDTH)
            })
            .collect();
        let track = Track::curved(&format!("theme = \"test\"\npoints = [{points}]\n{extra}"));
        let grid = GridSize::new(karts).unwrap();
        Race::new(
            Arc::new(track.unwrap()),
            grid,
            Tuning::default(),
            sim::Items::PutAway,
        )
    }

    fn road(race: &Race, index: usize, lane: f32, speed: f32) -> Road<'_> {
        let (id, kart) = race.karts().nth(index).unwrap();
        let style = Style {
            lane,
            pace: 0.9,
            ..Styles::of_the_grid().of(id)
        };
        Road {
            speed,
            ..Road::seen_from(race, id, kart, style)
        }
    }

    fn place(race: &mut Race, index: usize, distance: f32) {
        let id = race.grid().kart(index).unwrap();
        race.place(id, distance);
    }

    fn is_near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.02 * b.abs().max(1.0)
    }

    #[test]
    fn a_brick_that_lies_ahead_is_to_avoid() {
        let house = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let grid = GridSize::new(1).unwrap();
        let items = sim::Items::Out;
        let mut race = Race::new(Arc::new(house), grid, Tuning::default(), items);
        // On a straight.
        place(&mut race, 0, 40.0);
        let mut state = race.snapshot();
        state.karts[0].bag.brick = Some(sim::Brick {
            spot: 50.0.into(),
            offset: 2.0,
            lands: race.tick(),
        });
        race.restore(&state).unwrap();
        let seen: Vec<_> = road(&race, 0, 0.0, 25.0).to_avoid().collect();
        let [(ahead, across)] = seen[..] else {
            panic!("{seen:?}");
        };
        assert!((ahead - 10.0).abs() < 0.3, "{ahead}");
        assert_eq!(across, 2.0);
    }

    #[test]
    fn a_kart_on_its_line_turns_with_the_road() {
        let mut race = ring(1, "");
        place(&mut race, 0, 100.0);
        for speed in [5.0, 10.0, 25.0] {
            let road = road(&race, 0, 0.0, speed);
            assert!(is_near(road.bend(), speed / RADIUS), "{}", road.bend());
            let turn = road.turn_to_line();
            assert!(is_near(turn, speed / RADIUS), "{turn}");
        }
    }

    #[test]
    fn a_line_leaves_room_at_the_side_of_the_road() {
        let mut race = ring(1, "");
        place(&mut race, 0, 100.0);
        // A circle through the kart, along its heading, reaches the point aimed at.
        let turn = |lane: f32| {
            let radius = RADIUS - lane * (HALF_WIDTH - 1.3);
            let ahead = 10.0 / RADIUS;
            let (side, front) = (RADIUS - radius * ahead.cos(), radius * ahead.sin());
            2.0 * side * 25.0 / (side * side + front * front)
        };
        for lane in [-1.0, -0.5, 0.5, 1.0] {
            let seen = road(&race, 0, lane, 25.0).turn_to_line();
            assert!(is_near(seen, turn(lane)), "{lane}: {seen} {}", turn(lane));
        }
    }

    #[test]
    fn a_turn_allows_the_speed_at_which_a_drift_follows_it() {
        let slippery = Tuning::new(sim::Values {
            drift_angle: 0.015,
            drift_range: 0.01,
            ..Default::default()
        });
        let mut race = ring(1, "");
        place(&mut race, 0, 100.0);
        assert_eq!(road(&race, 0, 0.0, 20.0).fastest(), 0.9 * 25.0);
        race.retune(slippery.unwrap());
        let fastest = road(&race, 0, 0.0, 20.0).fastest();
        assert!(is_near(fastest, 0.4 * RADIUS), "{fastest}");
    }

    #[test]
    fn a_bold_bot_goes_faster_until_it_has_to_go_round_another_kart() {
        let mut race = ring(2, "");
        place(&mut race, 0, 0.0);
        place(&mut race, 1, 100.0);
        assert_eq!(road(&race, 1, 0.0, 20.0).fastest(), 0.9 * 38.0);
        place(&mut race, 0, 112.0);
        assert_eq!(road(&race, 1, 0.0, 20.0).fastest(), 0.9 * 25.0);
    }

    #[test]
    fn a_bold_bot_slows_down_before_it_would_take_off() {
        let coaster = include_str!("../../../tracks/coaster.toml");
        let track = Arc::new(Track::parse(coaster).unwrap());
        let grid = GridSize::new(2).unwrap();
        let mut race = Race::new(track.clone(), grid, Tuning::default(), sim::Items::PutAway);
        place(&mut race, 0, 0.0);
        let climb = |at: f32| {
            let forward = track.at(at).forward;
            forward.y.atan2(forward.x.hypot(forward.z))
        };
        let mut slowed = 0;
        for at in (60..track.length() as usize - 60).step_by(7) {
            let at = at as f32;
            place(&mut race, 1, at);
            let crest = (0..4)
                .map(|i| at + 8.0 * i as f32)
                .map(|from| (climb(from) - climb(from + 8.0)) / 8.0)
                .fold(0.0, f32::max);
            let flat = road(&race, 1, 0.0, 20.0).fastest();
            let allowed = 0.9 * 0.7 * (28.0 / crest).sqrt();
            assert!(flat <= allowed * 1.001, "{flat} at {at} m, not {allowed}");
            slowed += u32::from(is_near(flat, allowed));
        }
        assert!(slowed > 5, "{slowed}");
    }

    #[test]
    fn a_bold_bot_takes_off_from_a_jump_at_full_speed() {
        let stairs = include_str!("../../../tracks/stairs.toml");
        let track = Arc::new(Track::parse(stairs).unwrap());
        let grid = GridSize::new(2).unwrap();
        let mut race = Race::new(track, grid, Tuning::default(), sim::Items::PutAway);
        place(&mut race, 0, 0.0);
        place(&mut race, 1, 95.0);
        assert_eq!(road(&race, 1, 0.0, 25.0).fastest(), 38.0);
        let turn = |race: &Race, lane: f32| road(race, 1, lane, 25.0).turn_to_line();
        // It is in the middle, and goes to neither side at once.
        assert!(turn(&race, 1.0) > 0.0 && turn(&race, -1.0) < 0.0);
        assert_eq!(turn(&race, 0.5), turn(&race, 1.0));
        assert_eq!(turn(&race, -0.5), turn(&race, -1.0));
        place(&mut race, 1, 300.0);
        assert!(turn(&race, 0.5) < turn(&race, 1.0));
    }

    #[test]
    fn a_turn_slows_a_kart_before_it_comes() {
        let house = include_str!("../../../tracks/house.toml");
        let track = Arc::new(Track::parse(house).unwrap());
        let values = sim::Values {
            top_speed: 60.0,
            boost_speed: 60.0,
            ..Default::default()
        };
        let grid = GridSize::new(1).unwrap();
        let mut race = Race::new(
            track.clone(),
            grid,
            Tuning::new(values).unwrap(),
            sim::Items::PutAway,
        );
        let turning = race.turning(race.grid().kart(0).unwrap(), 20.0);
        let grip = turning.drift + turning.tighter / 2.0;
        let turn = |at: f32| angle(track.at(at).forward, track.at(at + 8.0).forward).abs() / 8.0;
        for i in 0..100 {
            let at = i as f32 * track.length() / 100.0;
            place(&mut race, 0, at);
            let sharpest = (0..4)
                .map(|i| turn(at + 8.0 * i as f32))
                .fold(0.0, f32::max);
            let fastest = road(&race, 0, 0.0, 20.0).fastest();
            let upright = (turning.upright * 20.0 / sharpest).sqrt();
            let expected = (grip / sharpest).min(upright).min(0.9 * 60.0);
            assert!(is_near(fastest, expected), "at {at} m");
        }
    }

    #[test]
    fn a_drifting_kart_is_steered_from_where_it_goes() {
        let mut race = ring(1, "");
        let id = race.grid().kart(0).unwrap();
        while race.clock() < 3.0 {
            let inputs = crate::complete(&race, &[]);
            race.step(|_| inputs[0]);
        }
        let asked = |drift| DriveInput {
            steer: Steer::new(0.5),
            pedal: Pedal::Accelerate,
            drift,
            ..DriveInput::default()
        };
        (0..40).for_each(|_| drop(race.step(|_| asked(Button::Down))));
        let turn = |race: &Race| road(race, 0, 0.0, 20.0).turn_to_line();
        let sideways = turn(&race);
        let body = race.kart(id).unwrap().body();
        let slip = angle(body.velocity, body.facing());
        assert!(slip > 0.1, "{slip}");
        race.step(|_| asked(Button::Up));
        assert!(sideways > turn(&race) + 0.1);
    }

    #[test]
    fn slower_karts_ahead_are_avoided() {
        let close = |cases: [(f32, f32); 9]| cases.map(|(ahead, closing)| is_close(ahead, closing));
        let cases = [
            (13.0, 1.0),
            (15.0, 1.0),
            (13.0, -1.0),
            (3.0, -1.0),
            (5.0, -1.0),
            (-0.5, -1.0),
            (-1.0, 1.0),
            (25.0, 20.0),
            (27.0, 20.0),
        ];
        let expected = [true, false, false, true, false, true, false, true, false];
        assert_eq!(close(cases), expected);
    }

    #[test]
    fn a_lane_that_is_taken_is_left_for_the_closest_free_one() {
        let lane =
            |lane, mine, others: &[(f32, f32)]| free_lane(lane, mine, 4.0, others.iter().copied());
        assert_eq!(lane(1.0, 0.0, &[]), 1.0);
        assert_eq!(lane(1.0, 0.0, &[(5.0, 0.9 - ROOM), (5.0, 1.1 + ROOM)]), 1.0);
        assert!(is_near(lane(1.0, 0.0, &[(5.0, 1.0)]), 1.0 - ROOM));
        assert!(is_near(lane(1.0, 1.1, &[(5.0, 1.0)]), 1.0 + ROOM));
        assert!(
            is_near(lane(1.0, 2.0, &[(5.0, 2.0)]), 2.0 - ROOM),
            "no room outside"
        );
        assert!(
            is_near(lane(-1.0, -2.0, &[(5.0, -2.0)]), ROOM - 2.0),
            "nor inside"
        );
        assert!(is_near(
            lane(0.0, 0.5, &[(9.0, 1.0), (5.0, -1.0)]),
            ROOM - 1.0
        ));
        assert_eq!(free_lane(0.0, 0.0, 1.0, [(5.0, 0.0)].into_iter()), 0.0);
    }

    #[test]
    fn a_kart_sees_the_others_but_not_itself() {
        let mut race = ring(3, "");
        place(&mut race, 0, 100.0);
        place(&mut race, 2, 200.0);
        let mut lane = |ahead: f32, speed: f32| {
            place(&mut race, 1, 100.0 + ahead);
            road(&race, 0, 0.0, speed).beside_others(0.5, 4.0)
        };
        assert_eq!(lane(50.0, 20.0), 0.5);
        assert!(is_near(lane(10.0, 20.0), -ROOM));
        assert_eq!(lane(10.0, 0.0), 0.5, "as fast");
        assert_eq!(lane(-10.0, 20.0), 0.5);

        while race.clock() < 3.0 {
            let inputs = crate::complete(&race, &[]);
            race.step(|kart| inputs[kart.index()]);
        }
        let ahead = race.karts().nth(1).unwrap().1.progress().distance;
        place(&mut race, 0, ahead - 10.0);
        let theirs = |speed: f32| road(&race, 0, 0.0, speed).beside_others(0.5, 4.0);
        assert_eq!(theirs(5.0), 0.5, "it goes away");
    }

    #[test]
    fn a_chosen_fork_is_followed_from_where_it_leaves_to_where_it_joins() {
        let mut race = ring(10, FORK);
        let fork = Way::Fork(0);
        let (way, [leaves, joins]) = race.track().openings().next().unwrap();
        assert_eq!(way, fork);
        assert!((59.0..61.0).contains(leaves.start()) && (159.0..161.0).contains(joins.end()));
        let takes = |id: &KartId| Styles::of_the_grid().of(*id).takes(0, 0);
        let taker = race.grid().karts().find(takes).unwrap();
        let other = race.grid().karts().find(|id| !takes(id)).unwrap();
        let mut seen = |id: KartId, from: f32, metres: f32| {
            race.place(id, from);
            let kart = race.kart(id).unwrap();
            let spot = way_on(race.track(), kart, Styles::of_the_grid().of(id), metres);
            assert_eq!(spot.distance, from + metres);
            spot.way
        };
        let open = leaves.end();
        for (from, metres, way) in [
            (50.0, 9.0, Way::Lap),
            (50.0, 11.0, fork),
            (50.0, 109.0, fork),
            (50.0, 111.0, Way::Lap),
            (open - 0.5, 0.0, fork),
            (open + 0.5, 0.0, Way::Lap),
            (open + 0.5, 20.0, Way::Lap),
            (200.0, 20.0, Way::Lap),
        ] {
            assert_eq!(seen(taker, from, metres), way, "{from} + {metres}");
            assert_eq!(seen(other, from, metres), Way::Lap);
        }
    }
}
