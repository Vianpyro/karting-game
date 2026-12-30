//! Reads the race for what it sounds like.
//!
//! The network corrects a race that was already heard: what happened may move by some ticks, or only
//! be known later. So sounds follow the state of each kart, and the same one waits before it comes
//! again. Contacts leave no trace in the state and are taken from the events.

use std::collections::HashMap;
use std::ops::Range;

use bevy::prelude::*;
use input::{DriveInput, Pedal};
use sim::{Bag, Boost, Kart as Racer, KartId, LAPS, Motion, Race, Slot, Tick};
use sound::{
    Cue, Effect, Finish, GRAVEL, Hum, KARTS, Kart, Listener, Place, ROAD, Trick, Whereabouts, Whose,
};

use crate::race::Driving;
use crate::views::cell;

/// Ticks before the same sound comes again: a quarter of a second, as far as a station can be ahead
/// of the server.
const HOLD: u32 = 30;
/// Ticks that a slow frame may catch up. Beyond, the race was moved by hand.
const LEAP: u32 = 60;
/// A boost that gains less is the same one.
const NEW_BOOST: f32 = 0.1;
/// Slower contacts are karts that lean on each other, in metres per second.
pub(crate) const TOUCH: f32 = 1.0;
const HARDEST: f32 = 10.0;
/// The engine and the driver, above the ground.
pub(crate) const HEIGHT: Vec3 = Vec3::new(0.0, 0.8, 0.0);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Noise {
    Boost(usize),
    Landing(usize),
    Fall(usize),
    Contact(usize, usize),
    Trick(usize, Trick),
}

/// How far a kart is in the race. A later stage is greater.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    /// Laps completed.
    Lap(i32),
    Finished,
}

impl Stage {
    fn of(kart: &Racer) -> Self {
        match kart.finished() {
            Some(_) => Self::Finished,
            None => Self::Lap(kart.progress().laps),
        }
    }

    /// What tells a driver that they are there.
    fn effect(self, id: KartId, race: &Race) -> Option<Effect> {
        match self {
            Self::Lap(..1) => None,
            Self::Lap(laps) if laps == LAPS - 1 => Some(Effect::LastLap),
            Self::Lap(_) => Some(Effect::Lap),
            Self::Finished => {
                let ahead = race.ranking().into_iter().take_while(|other| *other != id);
                Some(Effect::Finish(finish(ahead.count(), race.grid().get())))
            }
        }
    }
}

fn finish(ahead: usize, karts: usize) -> Finish {
    match ahead {
        0 => Finish::First,
        _ if ahead + 1 == karts => Finish::Last,
        1 | 2 => Finish::Podium,
        _ => Finish::Middle,
    }
}

#[derive(Clone, Copy)]
struct Seen {
    motion: Motion,
    boost: f32,
    bag: Bag,
    /// The furthest one, so that a correction or a kart that turns back does not repeat it.
    stage: Stage,
}

#[derive(Default)]
pub(super) struct Follower {
    /// The karts of the players, who alone are told their laps.
    views: Range<usize>,
    seen: Vec<Seen>,
    tick: u32,
    /// Seconds left before the start, rounded up.
    countdown: Option<i32>,
    last: HashMap<Noise, u32>,
}

impl Follower {
    pub(super) fn new(views: Range<usize>) -> Self {
        Self {
            views,
            ..Self::default()
        }
    }

    /// What to play after a tick, or None when the race did not move.
    pub(super) fn follow(
        &mut self,
        race: &Race,
        contacts: impl Iterator<Item = ([KartId; 2], f32)>,
    ) -> Option<Vec<Cue>> {
        let tick = race.tick().count();
        if tick == self.tick && !self.seen.is_empty() {
            return None;
        }
        if tick < self.tick || tick - self.tick > LEAP || self.seen.len() != race.grid().get() {
            *self = Self::new(self.views.clone());
        }
        self.tick = tick;
        let mut cues = Vec::new();
        cues.extend(self.count_down(race));
        let mut seen = Vec::with_capacity(race.grid().get());
        for (id, kart) in race.karts() {
            let mut stage = Stage::of(kart);
            let boost = kart.boost_left(race.tick());
            if let Some(before) = self.seen.get(id.index()).copied() {
                let (motion, gained) = (before.motion, boost - before.boost);
                let moved = self.moved(id.index(), motion, kart.motion());
                let boosted = (gained > NEW_BOOST && self.is_new(Noise::Boost(id.index())))
                    .then_some(Effect::Boost(boost));
                let arrived = (stage > before.stage && self.views.contains(&id.index()))
                    .then(|| stage.effect(id, race))
                    .flatten();
                stage = stage.max(before.stage);
                let tricks = self.tricks(id.index(), &before, kart, race.tick());
                let effects = moved.into_iter().chain(boosted).chain(arrived);
                let effects = effects.chain(tricks);
                cues.extend(effects.map(|effect| Cue {
                    kart: Some(id.index()),
                    effect,
                }));
            }
            seen.push(Seen {
                motion: kart.motion(),
                boost,
                bag: kart.bag,
                stage,
            });
        }
        for (karts, speed) in contacts.filter(|(_, speed)| *speed > TOUCH) {
            let [first, second] = karts.map(KartId::index);
            let noise = Noise::Contact(first, second);
            let is_new = self.is_new(noise);
            // One that lasts is one sound.
            self.last.insert(noise, tick);
            if is_new {
                cues.push(Cue {
                    kart: Some(first),
                    effect: Effect::Hit((speed / HARDEST).min(1.0)),
                });
            }
        }
        self.seen = seen;
        Some(cues)
    }

    fn count_down(&mut self, race: &Race) -> Option<Cue> {
        let left = (-race.clock()).ceil().max(0.0) as i32;
        let before = self.countdown.replace(left);
        let effect = match before {
            Some(before) if left >= before => return None,
            None if self.tick > HOLD => return None,
            _ if left > 0 => Effect::Count,
            _ => Effect::Go,
        };
        Some(Cue { kart: None, effect })
    }

    fn moved(&mut self, kart: usize, before: Motion, now: Motion) -> Option<Effect> {
        use Motion::{Airborne, Respawning};
        match (before, now) {
            (Respawning { .. }, Respawning { .. }) => None,
            (_, Respawning { .. }) => self.is_new(Noise::Fall(kart)).then_some(Effect::Fall),
            // A fall that was corrected did not happen, and nobody comes back from it.
            (Respawning { .. }, _) => self.has_waited(Noise::Fall(kart)).then_some(Effect::Return),
            (Airborne { .. }, Airborne { .. }) => None,
            (Airborne { .. }, _) => self.is_new(Noise::Landing(kart)).then_some(Effect::Landing),
            _ => None,
        }
    }

    fn tricks(&mut self, kart: usize, before: &Seen, now: &Racer, tick: Tick) -> Vec<Effect> {
        let (old, new) = (before.bag, now.bag);
        let is_ours = self.views.contains(&kart);
        let is_drawn = matches!(
            (old.slot, new.slot),
            (Slot::Drawing { .. }, Slot::Holding(_))
        );
        let was_opened = old.slot == Slot::Empty && matches!(new.slot, Slot::Drawing { .. });
        let is_spun = |motion| matches!(motion, Motion::SpunOut { .. });
        // One that ends by itself pops too.
        let had_bubble = tick < old.bubble_until.next().next();
        let tricks = [
            (Trick::Opened, was_opened),
            (Trick::Drawn, is_drawn && is_ours),
            (
                Trick::Thrown,
                new.brick
                    .is_some_and(|new| old.brick.is_none_or(|old| old.lands != new.lands)),
            ),
            (
                Trick::Blown,
                !(tick < old.bubble_until) && now.has_bubble(tick),
            ),
            (Trick::Popped, had_bubble && !now.has_bubble(tick)),
            (
                Trick::SpunOut,
                !is_spun(before.motion) && is_spun(now.motion()),
            ),
        ];
        let heard = tricks
            .into_iter()
            .filter(|(trick, happens)| *happens && self.is_new(Noise::Trick(kart, *trick)));
        heard.map(|(trick, _)| Effect::Trick(trick)).collect()
    }

    fn has_waited(&self, noise: Noise) -> bool {
        let last = self.last.get(&noise);
        last.is_none_or(|last| self.tick - last > HOLD)
    }

    fn is_new(&mut self, noise: Noise) -> bool {
        let is_new = self.has_waited(noise);
        if is_new {
            self.last.insert(noise, self.tick);
        }
        is_new
    }
}

/// Who hears the race.
#[derive(Clone, Copy)]
pub(super) enum Watcher {
    /// One player, behind this camera.
    Alone(Transform),
    /// Several in front of one screen: a kart is heard where its view is.
    Together,
}

pub(super) fn karts(driving: &Driving, watcher: Watcher) -> [Option<Kart>; KARTS] {
    let race = driving.race();
    let views = driving.views();
    let of_players: Vec<_> = race
        .karts()
        .skip(views.start)
        .take(views.len())
        .map(|(id, kart)| (id, kart.body().position))
        .collect();
    let mut karts = [None; KARTS];
    for ((id, kart), heard) in race.karts().zip(&mut karts) {
        let at = kart.body().position;
        let nearest = of_players
            .iter()
            .enumerate()
            .map(|(view, (_, player))| (view, player.distance(at)))
            .min_by(|(_, a), (_, b)| a.total_cmp(b));
        let Some((view, away)) = nearest else {
            continue;
        };
        let is_player = views.contains(&id.index());
        let place = match watcher {
            Watcher::Alone(_) if is_player => Place::Around(Vec3::ZERO),
            Watcher::Alone(camera) => around(&camera, at, of_players[view].1),
            Watcher::Together => Place::Screen(side(view, views.len())),
        };
        let whose = if is_player {
            Whose::Player
        } else {
            Whose::Other(fading(away))
        };
        *heard = Some(Kart {
            view,
            ..describe(race, id, kart, driving.asked(id), place, whose)
        });
    }
    karts
}

/// Where the rays start and what they look for.
pub(super) fn whereabouts(driving: &Driving) -> Whereabouts {
    let (race, views) = (driving.race(), driving.views());
    let players = race.karts().skip(views.start).take(views.len());
    let listeners: Vec<_> = players
        .map(|(_, kart)| Listener {
            at: kart.body().position + HEIGHT,
            right: kart.body().facing().cross(Vec3::Y),
        })
        .collect();
    let mut karts = [None; KARTS];
    for ((id, kart), hidden) in race.karts().zip(&mut karts) {
        let at = kart.body().position + HEIGHT;
        if !views.contains(&id.index()) {
            let away = |listener: &Listener| listener.at.distance_squared(at);
            *hidden = (0..listeners.len())
                .min_by(|a, b| away(&listeners[*a]).total_cmp(&away(&listeners[*b])))
                .map(|view| (view, at));
        }
    }
    Whereabouts { listeners, karts }
}

/// The same for a race that is filmed, heard from the camera.
pub(super) fn whereabouts_from(race: &Race, camera: &Transform) -> Whereabouts {
    let listener = Listener {
        at: camera.translation,
        right: *camera.right(),
    };
    let mut karts = [None; KARTS];
    for ((_, kart), hidden) in race.karts().zip(&mut karts) {
        *hidden = Some((0, kart.body().position + HEIGHT));
    }
    Whereabouts {
        listeners: vec![listener],
        karts,
    }
}

/// The karts of a race, around the camera that films it.
pub(super) fn filmed(
    race: &Race,
    camera: &Transform,
    asked: impl Fn(KartId) -> Option<DriveInput>,
) -> [Option<Kart>; KARTS] {
    let mut karts = [None; KARTS];
    for ((id, kart), heard) in race.karts().zip(&mut karts) {
        let at = kart.body().position;
        let place = around(camera, at, camera.translation);
        let whose = Whose::Other(fading(at.distance(camera.translation)));
        *heard = Some(describe(race, id, kart, asked(id), place, whose));
    }
    karts
}

fn describe(
    race: &Race,
    id: KartId,
    kart: &Racer,
    asked: Option<DriveInput>,
    place: Place,
    whose: Whose,
) -> Kart {
    let tuning = race.tuning_of(id);
    let input = asked.unwrap_or_default();
    let pushes = input.pedal == Pedal::Accelerate && kart.finished().is_none();
    let load = match (kart.motion(), pushes) {
        (Motion::OnGrid { .. }, _) => 0.25,
        (_, false) => 0.0,
        // A climb, a turn or the end of a boost are heard in what the engine gives.
        (_, true) => {
            let push = race.forces(id, input).map_or(tuning.engine, |f| f.push);
            0.35 + 0.65 * (push / tuning.engine).clamp(0.0, 1.0)
        }
    };
    let hum = match kart.motion() {
        Motion::Drifting { charge, .. } => match charge.boost(tuning) {
            None => Hum::Drifting,
            Some(Boost::Small) => Hum::Charged,
            Some(Boost::Large) => Hum::FullyCharged,
        },
        Motion::Airborne { .. } | Motion::Stranded { .. } => Hum::Airborne,
        _ => Hum::Rolling,
    };
    let track = race.track();
    let spot = track.place(kart.body().position, kart.progress().spot());
    let is_beside = spot.offset.abs() > track.at(spot.spot()).half_width;
    Kart {
        speed: kart.body().speed().abs() / tuning.top_speed,
        load,
        hum,
        on: if is_beside { &GRAVEL } else { &ROAD },
        place,
        whose,
        view: 0,
    }
}

/// How loud a kart without a view is, this far from the nearest one that has one.
fn fading(away: f32) -> f32 {
    0.85 / (1.0 + away / 8.0) * (1.0 - away / 70.0).max(0.0)
}

/// From -1, the left of the screen, to 1.
fn side(view: usize, views: usize) -> f32 {
    const SCREEN: UVec2 = UVec2::splat(1200);
    let middle = cell(view, views, SCREEN).as_rect().center().x;
    2.0 * middle / SCREEN.x as f32 - 1.0
}

/// The camera is some way behind the player, whose own kart has to be the nearest.
fn around(camera: &Transform, at: Vec3, player: Vec3) -> Place {
    let from = at - camera.translation;
    let own = player.distance(camera.translation);
    let near = (from.length() - own).max(0.5) / from.length().max(0.5);
    let from = from * near;
    Place::Around(Vec3::new(
        from.dot(*camera.right()),
        from.dot(*camera.up()),
        from.dot(*camera.forward()),
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use input::{DriveInput, Steer};
    use protocol::{race::RaceId, room::RaceView};
    use replay::{Setup, Timeline};
    use sim::{GridSize, TICKS_PER_SECOND, Tuning};

    use super::*;

    const HOUSE: &str = include_str!("../../../../tracks/house.toml");

    fn setup(karts: usize) -> Setup {
        Setup::new(
            HOUSE,
            GridSize::new(karts).unwrap(),
            Tuning::default(),
            sim::Items::PutAway,
        )
        .unwrap()
    }

    fn first() -> KartId {
        GridSize::new(1).unwrap().karts().next().unwrap()
    }

    const AWAY: DriveInput = DriveInput {
        steer: Steer::STRAIGHT,
        pedal: Pedal::Accelerate,
        drift: input::Button::Up,
        item: None,
        driving: input::DrivingMode::Automatic,
    };

    fn effects(cues: Option<Vec<Cue>>) -> Vec<Effect> {
        cues.unwrap().into_iter().map(|cue| cue.effect).collect()
    }

    /// Runs a race, and gives each effect with its tick.
    fn heard(
        race: &mut Race,
        follower: &mut Follower,
        ticks: u32,
        input: DriveInput,
    ) -> Vec<(u32, Effect)> {
        let mut heard = Vec::new();
        for _ in 0..ticks {
            race.step(|_| input);
            let tick = race.tick().count();
            let now = effects(follower.follow(race, std::iter::empty()));
            heard.extend(now.into_iter().map(|effect| (tick, effect)));
        }
        heard
    }

    fn falls(heard: &[(u32, Effect)]) -> usize {
        let falls = heard.iter().filter(|(_, e)| *e == Effect::Fall);
        falls.count()
    }

    #[test]
    fn what_comes_out_of_a_box_is_heard_once() {
        let later = |tick: Tick, seconds| Tick::new(tick.count() + seconds * TICKS_PER_SECOND);
        let grid = GridSize::new(2).unwrap();
        let setup = Setup::new(HOUSE, grid, Tuning::default(), sim::Items::Out).unwrap();
        let mut race = setup.race();
        let mut follower = Follower {
            views: 0..1,
            ..Follower::default()
        };
        heard(&mut race, &mut follower, 480, AWAY);
        let mut with = |change: &dyn Fn(&mut Racer, Tick)| {
            let mut snapshot = race.snapshot();
            let mut listen = |snapshot: &mut sim::Snapshot| {
                snapshot.tick = Tick::new(snapshot.tick.count() + 1);
                race.restore(snapshot).unwrap();
                effects(follower.follow(&race, std::iter::empty()))
            };
            for kart in &mut snapshot.karts {
                kart.bag = Bag::default();
                kart.motion = Motion::Rolling;
            }
            listen(&mut snapshot);
            let now = snapshot.tick;
            change(&mut snapshot.karts[0], now);
            let told = listen(&mut snapshot);
            assert_eq!(listen(&mut snapshot), []);
            told
        };
        let opened = with(&|kart, now| {
            let until = later(now, 1);
            kart.bag.slot = Slot::Drawing { until };
        });
        assert_eq!(opened, [Effect::Trick(Trick::Opened)]);
        let blown = with(&|kart, now| kart.bag.bubble_until = later(now, 5));
        assert_eq!(blown, [Effect::Trick(Trick::Blown)]);
        let spun_out = with(&|kart, now| {
            let until = later(now, 1);
            kart.motion = Motion::SpunOut { until };
        });
        assert_eq!(spun_out, [Effect::Trick(Trick::SpunOut)]);
        let thrown = with(&|kart, now| {
            kart.bag.brick = Some(sim::Brick {
                spot: kart.progress.spot(),
                offset: 0.0,
                lands: now,
            });
        });
        assert_eq!(thrown, [Effect::Trick(Trick::Thrown)]);
    }

    #[test]
    fn the_countdown_is_heard_once_a_second() {
        let (mut race, mut follower) = (setup(2).race(), Follower::default());
        let heard = heard(&mut race, &mut follower, 480, DriveInput::default());
        let effects: Vec<_> = heard.iter().map(|(_, effect)| *effect).collect();
        let count = Effect::Count;
        assert_eq!(effects, [count, count, count, Effect::Go]);
        let ticks: Vec<_> = heard.iter().map(|(tick, _)| *tick).collect();
        assert!(
            ticks.windows(2).all(|two| two[1] - two[0] >= 119),
            "{ticks:?}"
        );
        assert_eq!(ticks[3], 360);
    }

    #[test]
    fn players_are_told_their_laps_and_how_they_finish() {
        let mut race = setup(5).race();
        let mut follower = Follower::new(1..5);
        let mut heard = Vec::new();
        while race.karts().any(|(_, kart)| kart.finished().is_none()) {
            let inputs = bots::complete(&race, &[None; 5]);
            race.step(|id| inputs[id.index()]);
            let cues = follower.follow(&race, std::iter::empty()).unwrap();
            let told = cues.into_iter().filter(|cue| {
                matches!(
                    cue.effect,
                    Effect::Lap | Effect::LastLap | Effect::Finish(_)
                )
            });
            heard.extend(told.map(|cue| (cue.kart.unwrap(), cue.effect)));
        }
        let ranking = race.ranking();
        for (id, _) in race.karts() {
            let told = heard.iter().filter(|(kart, _)| *kart == id.index());
            let told: Vec<_> = told.map(|(_, effect)| *effect).collect();
            let ahead = ranking.iter().take_while(|other| **other != id).count();
            let end = Effect::Finish(finish(ahead, 5));
            match id.index() {
                0 => assert_eq!(told, [], "nobody is in front of this screen"),
                _ => assert_eq!(told, [Effect::Lap, Effect::LastLap, end]),
            }
        }
    }

    #[test]
    fn each_place_has_its_end() {
        use Finish::{First, Last, Middle, Podium};
        let ends = |karts: usize| {
            (0..karts)
                .map(|ahead| finish(ahead, karts))
                .collect::<Vec<_>>()
        };
        assert_eq!(ends(1), [First]);
        assert_eq!(ends(2), [First, Last]);
        assert_eq!(ends(3), [First, Podium, Last]);
        assert_eq!(ends(6), [First, Podium, Podium, Middle, Middle, Last]);
    }

    #[test]
    fn a_lap_undone_by_a_correction_is_told_once() {
        let mut race = setup(1).race();
        let mut follower = Follower::new(0..1);
        let mut turn = |kart: Option<Racer>| {
            let input = bots::complete(&race, &[None]);
            race.step(|_| input[0]);
            if let Some(kart) = kart {
                race.put_back(first(), kart);
            }
            let cues = effects(follower.follow(&race, std::iter::empty()));
            (*race.kart(first()).unwrap(), cues.contains(&Effect::Lap))
        };
        let mut before = turn(None).0;
        let after = (0..10_000).find_map(|_| {
            let (kart, is_told) = turn(None);
            if !is_told {
                before = kart;
            }
            is_told.then_some(kart)
        });
        let after = after.unwrap();
        assert_eq!((before.progress().laps, after.progress().laps), (0, 1));
        assert!(!turn(Some(before)).1);
        assert!(!turn(Some(after)).1);
    }

    #[test]
    fn a_fall_moved_by_a_correction_is_heard_once() {
        let (mut race, mut follower) = (setup(1).race(), Follower::default());
        let mut states = Vec::new();
        let fell = loop {
            let away = DriveInput {
                steer: Steer::new(1.0),
                ..AWAY
            };
            let heard = heard(&mut race, &mut follower, 1, away);
            states.push(*race.kart(first()).unwrap());
            if falls(&heard) == 1 {
                break states.len();
            }
            assert!(states.len() < 2400, "it never falls");
        };
        // The server says that the kart is still above the ground.
        race.put_back(first(), states[fell - 8]);
        let after = heard(&mut race, &mut follower, 200, DriveInput::default());
        assert_eq!(falls(&after), 0, "{after:?}");
        let returns = after.iter().filter(|(_, e)| *e == Effect::Return);
        assert_eq!(returns.count(), 1, "{after:?}");
    }

    #[test]
    fn a_boost_known_late_is_heard_and_its_correction_is_not() {
        let mut race = setup(1).race();
        let mut follower = Follower::default();
        heard(&mut race, &mut follower, 500, AWAY);
        // Only the state says it, as for a player of another station.
        let mut elsewhere = race.clone();
        let track = race.track();
        let pad = track.boost_pads()[1].position;
        let mut metres = (0..track.length() as u32).map(|metre| metre as f32);
        let before = metres.find(|metre| track.at(*metre).position.distance(pad) < 10.0);
        elsewhere.place(first(), before.unwrap());
        let boosted = |race: &mut Race| {
            let mut ticks = 0;
            while race.kart(first()).unwrap().boost_left(race.tick()) < 0.5 {
                race.step(|_| AWAY);
                ticks += 1;
                assert!(ticks < 600, "the pad gave no boost");
            }
            *race.kart(first()).unwrap()
        };
        let kart = boosted(&mut elsewhere);
        while race.tick() < elsewhere.tick() {
            heard(&mut race, &mut follower, 1, DriveInput::default());
        }
        let calm = *race.kart(first()).unwrap();
        let boosts = |cues| {
            let effects = effects(cues);
            effects
                .iter()
                .filter(|e| matches!(e, Effect::Boost(_)))
                .count()
        };
        let mut turn = |race: &mut Race, kart| {
            race.step(|_| DriveInput::default());
            race.put_back(first(), kart);
            boosts(follower.follow(race, std::iter::empty()))
        };
        assert_eq!(turn(&mut race, kart), 1);
        assert_eq!(turn(&mut race, calm), 0);
        assert_eq!(turn(&mut race, kart), 0, "corrected twice");
        (0..60).for_each(|_| assert_eq!(turn(&mut race, kart), 0, "it lasts"));
    }

    #[test]
    fn a_contact_that_lasts_is_one_sound() {
        let mut race = setup(2).race();
        let mut follower = Follower::default();
        let karts: Vec<_> = race.grid().karts().collect();
        let touch = ([karts[0], karts[1]], 5.0);
        let mut hits = Vec::new();
        for tick in 0..200 {
            race.step(|_| DriveInput::default());
            let touches = !(50..=120).contains(&tick);
            let cues = follower.follow(&race, touches.then_some(touch).into_iter());
            let hit = effects(cues).contains(&Effect::Hit(0.5));
            hits.extend(hit.then_some(tick));
        }
        assert_eq!(hits, [0, 121]);
        race.step(|_| DriveInput::default());
        let cues = follower.follow(&race, std::iter::once((touch.0, 0.5)));
        assert_eq!(cues, Some(Vec::new()), "too soft");
        assert_eq!(follower.follow(&race, std::iter::once(touch)), None);
    }

    #[test]
    fn going_back_in_a_race_plays_nothing() {
        let mut race = setup(1).race();
        let early = race.snapshot();
        let mut follower = Follower::default();
        heard(&mut race, &mut follower, 1000, AWAY);
        race.restore(&early).unwrap();
        (0..500).for_each(|_| _ = race.step(|_| AWAY));
        assert_eq!(effects(follower.follow(&race, std::iter::empty())), []);
    }

    #[test]
    fn views_and_others_have_their_place() {
        let driving = Driving::workshop(Timeline::new(setup(4)));
        let together = karts(&driving, Watcher::Together);
        let sides = together.map(|kart| kart.map(|kart| kart.place));
        let [left, right] = [-0.5, 0.5].map(|side| Some(Place::Screen(side)));
        assert_eq!(sides[..5], [left, right, left, right, None]);
        assert!(
            together
                .iter()
                .flatten()
                .all(|kart| kart.whose == Whose::Player)
        );
        assert_eq!(together[0].unwrap().load, 0.25);

        let camera = Transform::from_xyz(0.0, 2.0, 5.0);
        let at = |at| around(&camera, at, Vec3::ZERO);
        let Place::Around(right) = at(Vec3::new(10.0, 2.0, 5.0)) else {
            panic!("it is around the player");
        };
        assert!((right.x - 4.615).abs() < 1e-3 && right.y.abs() < 1e-5 && right.z.abs() < 1e-5);
        let Place::Around(behind) = at(Vec3::new(0.0, 2.0, 25.0)) else {
            panic!("it is around the player");
        };
        assert!(behind.z < -14.0, "{behind}");
        assert_eq!((fading(0.0), fading(100.0)), (0.85, 0.0));
        assert!((fading(8.0) - 0.3764).abs() < 1e-3);
    }

    #[test]
    fn a_jump_lands_once_and_a_long_gap_is_not_told() {
        let mut race = setup(1).race();
        let mut follower = Follower::default();
        let away = DriveInput {
            steer: Steer::new(1.0),
            ..AWAY
        };
        let (mut on_road, mut in_the_air) = (None, None);
        while !matches!(
            race.kart(first()).unwrap().motion(),
            Motion::Respawning { .. }
        ) {
            let kart = *race.kart(first()).unwrap();
            match kart.motion() {
                Motion::Airborne { .. } => in_the_air = in_the_air.or(Some(kart)),
                _ => on_road = Some(kart),
            }
            heard(&mut race, &mut follower, 1, away);
        }
        let fallen = *race.kart(first()).unwrap();
        let mut turn = |ticks: u32, kart| {
            (0..ticks).for_each(|_| _ = race.step(|_| DriveInput::default()));
            race.put_back(first(), kart);
            effects(follower.follow(&race, std::iter::empty()))
        };
        let (on_road, in_the_air) = (on_road.unwrap(), in_the_air.unwrap());
        turn(100, on_road);
        assert_eq!(turn(1, in_the_air), []);
        assert_eq!(turn(1, in_the_air), []);
        assert_eq!(turn(1, on_road), [Effect::Landing]);
        assert_eq!(turn(LEAP, fallen), [Effect::Fall]);
        turn(100, on_road);
        assert_eq!(turn(LEAP + 1, fallen), []);
    }

    #[test]
    fn a_player_is_at_the_centre_and_the_others_fade() {
        let view = RaceView {
            id: RaceId(1),
            track: HOUSE.into(),
            grid: GridSize::new(3).unwrap().into(),
            first: 1,
            karts: 1,
            items: sim::Items::PutAway,
        };
        let driving = Driving::live(&view, false).unwrap();
        let camera = Transform::from_xyz(3.0, 40.0, 5.0);
        let heard = karts(&driving, Watcher::Alone(camera));
        let [Some(before), Some(own), Some(after)] = heard[..3] else {
            panic!("three karts race");
        };
        assert_eq!(
            (own.place, own.whose),
            (Place::Around(Vec3::ZERO), Whose::Player)
        );
        for other in [before, after] {
            assert_ne!(other.place, own.place);
            assert!(matches!(other.whose, Whose::Other(level) if level < 0.85));
        }
    }

    #[test]
    fn karts_are_heard_around_the_camera_that_films_them() {
        let view = RaceView {
            id: RaceId(1),
            track: HOUSE.into(),
            grid: GridSize::new(3).unwrap().into(),
            first: 0,
            karts: 1,
            items: sim::Items::PutAway,
        };
        let driving = Driving::live(&view, false).unwrap();
        let race = driving.race();
        let at = race.kart(first()).unwrap().body().position;
        let camera = Transform::from_translation(at + Vec3::new(0.0, 0.0, 10.0));
        let heard = filmed(race, &camera, |_| Some(AWAY));
        assert_eq!(heard.iter().flatten().count(), 3);
        let Some(Kart {
            place: Place::Around(from),
            whose: Whose::Other(level),
            ..
        }) = heard[0]
        else {
            panic!("nobody drives here");
        };
        assert!((from - Vec3::new(0.0, 0.0, 10.0)).length() < 1e-3, "{from}");
        let further = Transform::from_translation(at + Vec3::new(0.0, 0.0, 60.0));
        let Some(Kart {
            whose: Whose::Other(less),
            ..
        }) = filmed(race, &further, |_| Some(AWAY))[0]
        else {
            panic!("nobody drives here");
        };
        assert!(less < 0.2 * level && less > 0.0, "{less} {level}");

        let mut timeline = Timeline::new(setup(1));
        (0..600).for_each(|_| _ = timeline.drive(&[AWAY], &[]));
        let moving = filmed(timeline.race(), &camera, |_| Some(AWAY))[0].unwrap();
        assert!(moving.speed > 0.5 && moving.load > 0.3, "{moving:?}");
    }

    #[test]
    fn rays_start_at_the_players_and_look_for_the_others() {
        let view = RaceView {
            id: RaceId(1),
            track: HOUSE.into(),
            grid: GridSize::new(5).unwrap().into(),
            first: 1,
            karts: 2,
            items: sim::Items::PutAway,
        };
        let driving = Driving::live(&view, false).unwrap();
        let bodies: Vec<_> = driving
            .race()
            .karts()
            .map(|(_, kart)| *kart.body())
            .collect();
        let above = |kart: usize| bodies[kart].position + Vec3::Y * 0.8;
        let now = whereabouts(&driving);
        let listeners: Vec<_> = now.listeners.iter().map(|listener| listener.at).collect();
        assert_eq!(listeners, [above(1), above(2)]);
        let ahead = Vec3::Y.cross(now.listeners[0].right);
        assert!(ahead.distance(bodies[1].facing()) < 1e-5);
        let nearest = |kart: usize| {
            let away = |player: usize| bodies[player].position.distance(bodies[kart].position);
            usize::from(away(2) < away(1))
        };
        let other = |kart| Some((nearest(kart), above(kart)));
        assert_eq!(
            now.karts[..6],
            [other(0), None, None, other(3), other(4), None]
        );
        assert_eq!((nearest(0), nearest(4)), (0, 1));
        let heard = karts(&driving, Watcher::Together).map(|kart| kart.map(|kart| kart.view));
        let expected = [nearest(0), 0, 1, nearest(3), nearest(4)].map(Some);
        assert_eq!(heard[..5], expected);
    }

    /// What a kart sounds like at each tick of a race alone.
    fn alone(ticks: usize, input: DriveInput) -> Vec<(Motion, Kart)> {
        let mut timeline = Timeline::new(setup(1));
        (0..=ticks).for_each(|_| _ = timeline.drive(&[input], &[]));
        let mut driving = Driving::workshop(timeline);
        let ticks = (0..ticks).map(|tick| {
            driving.seek(tick);
            let motion = driving.race().kart(first()).unwrap().motion();
            (motion, karts(&driving, Watcher::Together)[0].unwrap())
        });
        ticks.collect()
    }

    #[test]
    fn an_engine_works_while_its_driver_accelerates() {
        let race = alone(560, AWAY);
        let driven = race.iter().map(|(_, kart)| kart).skip(370);
        let loads = driven.clone().map(|kart| kart.load);
        let (least, most) = loads.fold((9.0_f32, 0.0_f32), |(a, b), x| (a.min(x), b.max(x)));
        assert!((0.35..0.9).contains(&least), "{least}");
        assert!((0.95..=1.0).contains(&most), "{most}");
        let fastest = driven.map(|kart| kart.speed).fold(0.0_f32, f32::max);
        assert!((0.7..1.3).contains(&fastest), "{fastest}");
        let between = race
            .iter()
            .filter(|(_, kart)| (0.6..0.9).contains(&kart.load));
        assert!(between.count() > 10, "it eases near its top speed");
        let still = alone(400, DriveInput::default());
        assert_eq!(still[390].1.load, 0.0);
    }

    #[test]
    fn a_kart_tells_what_its_wheels_do() {
        let away = DriveInput {
            steer: Steer::new(1.0),
            driving: input::DrivingMode::Manual,
            ..AWAY
        };
        let race = alone(1200, away);
        assert_eq!(race[400].1.on, &ROAD);
        let flying = race
            .iter()
            .position(|(m, _)| matches!(m, Motion::Airborne { .. }));
        let flying = flying.unwrap();
        assert_eq!(race[flying].1.hum, Hum::Airborne);
        assert_eq!(race[flying - 1].1.hum, Hum::Rolling);
        assert_eq!(race[flying - 1].1.on, &GRAVEL);

        let drift = DriveInput {
            steer: Steer::new(0.5),
            drift: input::Button::Down,
            ..AWAY
        };
        let race = alone(1200, drift);
        let drifts = race
            .iter()
            .find(|(m, _)| matches!(m, Motion::Drifting { .. }));
        assert_eq!(drifts.unwrap().1.hum, Hum::Drifting);
    }
}
