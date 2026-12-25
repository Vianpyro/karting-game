use glam::Vec3;
use sim::{KART_RADIUS, Kart, KartId, Motion, Race};
use track::{Sample, Spot, Track, Way};

use crate::style::Style;

/// How far ahead a bot aims, in seconds, and in metres when it is slow.
const AIM: f32 = 0.4;
const NEAREST_AIM: f32 = 6.0;
/// How far ahead a turn decides of a drift, in seconds.
const FORESIGHT: f32 = 0.7;
/// The speed is decided by the turns ahead, each measured over this many metres.
const TURN: f32 = 8.0;
const TURNS: usize = 4;
/// Room kept between the centre of the kart and the side of the road.
const MARGIN: f32 = 1.3;
/// Another kart is avoided from this far.
const CAUTION: f32 = 14.0;
/// And from this far even if it is not slower.
const NEAR: f32 = 4.0;
/// Room kept beside another kart.
const ROOM: f32 = 2.0 * KART_RADIUS + 0.6;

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

    /// The rate, in radians per second, that leads the kart back to its line.
    pub(crate) fn turn_to_line(&self) -> f32 {
        let reach = (self.speed * AIM).max(NEAREST_AIM);
        let road = self.ahead(reach);
        let room = (road.half_width - MARGIN).max(0.0);
        let lane = self.beside_others(self.style.lane * room, room);
        let aim = road.across(lane) - self.kart.body().position;
        // A drifting kart does not go where it faces.
        let heading = match self.kart.motion() {
            Motion::Drifting { .. } => self.kart.body().velocity,
            _ => self.kart.body().facing(),
        };
        2.0 * angle(heading, aim).sin() * self.speed / aim.length().max(1.0)
    }

    /// How fast the road turns under the kart from now on, in radians per second.
    pub(crate) fn bend(&self) -> f32 {
        angle(
            self.here.forward,
            self.ahead(self.speed * FORESIGHT).forward,
        ) / FORESIGHT
    }

    /// The speed the next turns allow.
    pub(crate) fn fastest(&self) -> f32 {
        let tuning = self.race.tuning();
        let grip = tuning.drift_turn + tuning.drift_range / 2.0;
        let mut from = self.here.forward;
        let mut sharpest = f32::EPSILON;
        for turn in 1..=TURNS {
            let to = self.ahead(turn as f32 * TURN).forward;
            sharpest = sharpest.max(angle(from, to).abs() / TURN);
            from = to;
        }
        (grip / sharpest).min(tuning.top_speed * self.style.pace)
    }

    fn ahead(&self, metres: f32) -> Sample {
        let track = self.race.track();
        track.at(way_on(track, self.kart, self.style, metres))
    }

    /// Its lane, or a free one beside the kart that is on it.
    fn beside_others(&self, lane: f32, room: f32) -> f32 {
        let me = self.kart.body();
        let across =
            |kart: &Kart, road: Sample| (kart.body().position - road.position).dot(road.right);
        let in_the_way = self
            .race
            .karts()
            .filter(|(id, _)| *id != self.id)
            .filter_map(|(_, other)| {
                let ahead = (other.body().position - me.position).dot(me.facing());
                let closing = self.speed - other.body().speed();
                let near = (-KART_RADIUS..NEAR).contains(&ahead)
                    || (NEAR..CAUTION).contains(&ahead) && closing > 0.0;
                if !near {
                    return None;
                }
                let theirs = across(other, self.race.track().at(other.progress().spot()));
                ((theirs - lane).abs() < ROOM).then_some((ahead, theirs))
            })
            .min_by(|(a, _), (b, _)| a.total_cmp(b));
        let Some((_, theirs)) = in_the_way else {
            return lane;
        };
        let mine = across(self.kart, self.here);
        [theirs - ROOM, theirs + ROOM]
            .into_iter()
            .filter(|beside| beside.abs() <= room)
            .min_by(|a, b| (a - mine).abs().total_cmp(&(b - mine).abs()))
            .unwrap_or(lane)
    }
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
