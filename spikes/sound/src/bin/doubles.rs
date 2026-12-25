//! Counts what a station would play twice, never or for nothing over the Internet, 80 ms there and
//! back, 10 ms of jitter and 2 % of loss as in the tests of `prediction`.

use std::collections::HashMap;
use std::sync::Arc;

use authority::Room;
use input::DriveInput;
use prediction::{Prediction, Progress};
use protocol::pairing::StationKey;
use protocol::race::{decode, encode};
use protocol::room::{StageView, StationMessage};
use session::StationId;
use sim::{Event, GridSize, KartEvent, Motion, Race, Tuning};
use track::Track;

const HOUSE: &str = include_str!("../../../../tracks/house.toml");
const RATE: usize = 960;
const TICK: usize = RATE / 120;
/// A quarter of a second, the longest a station can be ahead.
const HOLD: i64 = 30;

struct Dice(u32);
impl Dice {
    fn roll(&mut self, sides: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % sides
    }
}

struct Link(Dice, Vec<(usize, Vec<u8>)>);
impl Link {
    fn send(&mut self, now: usize, datagram: Vec<u8>) {
        if self.0.roll(100) >= 2 {
            let late = self.0.roll(11) as usize;
            self.1.push((now + 34 + late, datagram));
        }
    }
    fn receive(&mut self, now: usize) -> Vec<Vec<u8>> {
        self.1.extract_if(.., |(at, _)| *at <= now).map(|(_, d)| d).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Kind { Drift, Boost, Landing, Fall, Contact }
type Sound = (Kind, usize, usize);
type Heard = Vec<(i64, Sound)>;

struct Station {
    id: StationId,
    prediction: Prediction,
    clock: f64,
    up: Link,
    down: Link,
    events: Heard,
    followed: Heard,
    last: HashMap<Sound, i64>,
    before: Vec<(Motion, f32)>,
    /// Steers wrong now and then, as people do.
    clumsy: bool,
    slip: (f32, usize),
    dice: Dice,
}

fn of_event(event: &Event) -> Option<Sound> {
    Some(match event {
        Event::Contact { karts: [a, b], speed, .. } if *speed > 1.0 => (Kind::Contact, a.index(), b.index()),
        Event::Contact { .. } => return None,
        Event::Kart(kart, event) => {
            let kind = match event {
                KartEvent::Boosted(_) => Kind::Boost,
                KartEvent::DriftStarted(_) => Kind::Drift,
                KartEvent::Landed => Kind::Landing,
                KartEvent::Fell => Kind::Fall,
                _ => return None,
            };
            (kind, kart.index(), 0)
        }
    })
}

/// What changed between two looks at the same race.
fn of_state(before: &[(Motion, f32)], race: &Race) -> Vec<Sound> {
    let mut sounds = Vec::new();
    for ((id, kart), (motion, left)) in race.karts().zip(before) {
        let i = id.index();
        use Motion::*;
        match (motion, kart.motion()) {
            (Drifting { .. }, Drifting { .. }) => {}
            (_, Drifting { .. }) => sounds.push((Kind::Drift, i, 0)),
            (Airborne { .. }, Rolling) => sounds.push((Kind::Landing, i, 0)),
            (Respawning { .. }, Respawning { .. }) => {}
            (_, Respawning { .. }) => sounds.push((Kind::Fall, i, 0)),
            _ => {}
        }
        if kart.boost_left(race.tick()) > left + 0.1 {
            sounds.push((Kind::Boost, i, 0));
        }
    }
    sounds
}

fn look(race: &Race) -> Vec<(Motion, f32)> {
    race.karts().map(|(_, k)| (k.motion(), k.boost_left(race.tick()))).collect()
}

impl Station {
    fn advance(&mut self, now: usize) {
        for datagram in self.down.receive(now) {
            self.prediction.receive(&decode(&datagram).unwrap()).unwrap();
        }
        self.clock += self.prediction.speed() / TICK as f64;
        if self.clock >= 1.0 {
            self.clock -= 1.0;
            let race = self.prediction.race();
            let own = self.prediction.karts();
            let asked = bots::complete(race, &[]);
            if self.clumsy && now >= self.slip.1 {
                let wrong = self.dice.roll(3) == 0;
                self.slip = (if wrong { self.dice.roll(201) as f32 / 100.0 - 1.0 } else { 0.0 }, now + 200 + self.dice.roll(500) as usize);
            }
            let slip = self.slip.0;
            let inputs: Vec<_> = asked[own].iter().map(|input| Some(DriveInput { steer: input::Steer::new(input.steer.get() + slip), ..*input })).collect();
            if let Progress::Ran(events) = self.prediction.drive(&inputs) {
                let race = self.prediction.race();
                let tick = i64::from(race.tick().count());
                let told: Vec<_> = events.iter().filter_map(of_event).collect();
                self.events.extend(told.iter().map(|s| (tick, *s)));
                let contacts = told.into_iter().filter(|s| s.0 == Kind::Contact);
                for sound in of_state(&self.before, race).into_iter().chain(contacts) {
                    let quiet = self.last.get(&sound).is_none_or(|at| tick - at > HOLD);
                    if quiet {
                        self.followed.push((tick, sound));
                    }
                    if quiet || sound.0 == Kind::Contact {
                        self.last.insert(sound, tick);
                    }
                }
                self.before = look(race);
            }
        }
        if now.is_multiple_of(2 * TICK) && let Some(inputs) = self.prediction.outgoing() {
            self.up.send(now, encode(&inputs));
        }
    }
}

/// A contact lasts several ticks and is one sound.
fn grouped(heard: &Heard) -> Heard {
    let mut last = HashMap::new();
    heard.iter().copied().filter(|(tick, sound)| {
        let before = last.insert(*sound, *tick);
        sound.0 != Kind::Contact || before.is_none_or(|at: i64| tick - at > HOLD)
    }).collect()
}

/// Real sounds, those played, twice, for nothing, never.
fn compare(real: &Heard, played: &Heard) -> HashMap<Kind, [usize; 5]> {
    let mut found: HashMap<Kind, [usize; 5]> = HashMap::new();
    let mut taken = vec![0_usize; real.len()];
    for (tick, sound) in played {
        let count = found.entry(sound.0).or_default();
        count[1] += 1;
        let near = |(_, (at, other)): &(usize, &(i64, Sound))| other == sound && (at - tick).abs() <= HOLD;
        // The nearest one not played yet, or else one already played.
        let best = real.iter().enumerate().filter(near).min_by_key(|(i, (at, _))| (taken[*i], (at - tick).abs()));
        match best {
            None => count[3] += 1,
            Some((i, _)) => {
                count[2] += usize::from(taken[i] > 0);
                taken[i] += 1;
            }
        }
    }
    for ((_, sound), times) in real.iter().zip(&taken) {
        let count = found.entry(sound.0).or_default();
        count[0] += 1;
        count[4] += usize::from(*times == 0);
    }
    found
}

fn race(seed: u32, clumsy: bool) -> [HashMap<Kind, [usize; 5]>; 2] {
    let players = [2_u8, 1, 1, 1];
    let mut room = Room::new(HOUSE).unwrap();
    let ids: Vec<_> = players.iter().enumerate().map(|(i, count)| {
        let id = room.enter(StationKey::new([i as u8; 16])).unwrap();
        room.receive(id, StationMessage::Players(*count)).unwrap();
        id
    }).collect();
    room.receive(ids[0], StationMessage::Grid(GridSize::new(10).unwrap())).unwrap();
    room.receive(ids[0], StationMessage::Start).unwrap();
    let mut stations: Vec<_> = ids.iter().enumerate().map(|(i, id)| {
        let StageView::Race(view) = room.view(*id).unwrap().stage else { panic!() };
        let track = Arc::new(Track::parse(&view.track).unwrap());
        let race = Race::new(track, view.grid, Tuning::default());
        let first = usize::from(view.first);
        let link = |n| Link(Dice(seed * 1000 + 2 * i as u32 + n), Vec::new());
        Station {
            id: *id, before: look(&race),
            prediction: Prediction::new(view.id, race, first..first + usize::from(view.karts)),
            clock: 0.0, up: link(1), down: link(2), events: vec![], followed: vec![], last: HashMap::new(),
            clumsy, slip: (0.0, 0), dice: Dice(seed * 77 + i as u32 + 1),
        }
    }).collect();
    // The server says only its state: the same ticks run again give its events.
    let mut mirror = stations[0].prediction.race().clone();
    let mut real = Heard::new();
    for now in 0..60 * RATE {
        for station in &mut stations {
            for datagram in station.up.receive(now) {
                room.drive(station.id, &decode(&datagram).unwrap());
            }
        }
        if now.is_multiple_of(TICK) {
            room.tick();
            let state = room.state(ids[0]).unwrap();
            let known: Vec<Option<DriveInput>> = state.inputs.iter().map(|i| (*i).into()).collect();
            let asked = bots::complete(&mirror, &known);
            let events = mirror.step(|kart| asked[kart.index()]);
            let mut check = mirror.clone();
            check.restore(&state.snapshot).unwrap();
            assert_eq!(check.fingerprint(), mirror.fingerprint(), "the mirror is the server");
            let tick = i64::from(mirror.tick().count());
            real.extend(events.iter().filter_map(of_event).map(|s| (tick, s)));
        }
        for station in &mut stations {
            if now.is_multiple_of(2 * TICK) {
                station.down.send(now, encode(&room.state(station.id).unwrap()));
            }
            station.advance(now);
        }
    }
    // The end of the race on a station has not happened on the server yet.
    let real = grouped(&real);
    let end = i64::from(mirror.tick().count());
    let kept = |heard: &Heard| -> Heard { heard.iter().copied().filter(|(t, _)| *t <= end).collect() };
    let station = &stations[0];
    [compare(&real, &kept(&grouped(&station.events))), compare(&real, &kept(&station.followed))]
}

fn main() {
    for clumsy in [false, true] {
        println!("\n== 8 races of 60 s, 5 players on 4 screens and 5 bots, clumsy: {clumsy}");
        report(clumsy);
    }
}

fn report(clumsy: bool) {
    let races: Vec<_> = std::thread::scope(|threads| {
        let runs: Vec<_> = (1..=8).map(|seed| threads.spawn(move || race(seed, clumsy))).collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    for (which, name) in ["events of drive(), as they come", "state followed, held 250 ms"].iter().enumerate() {
        println!("{name}\n  kind       real  played  twice  for nothing  never");
        for kind in [Kind::Drift, Kind::Boost, Kind::Landing, Kind::Fall, Kind::Contact] {
            let mut sum = [0; 5];
            for race in &races {
                for (s, n) in sum.iter_mut().zip(race[which].get(&kind).copied().unwrap_or_default()) { *s += n; }
            }
            println!("  {:8} {:6} {:7} {:6} {:12} {:6}", format!("{kind:?}"), sum[0], sum[1], sum[2], sum[3], sum[4]);
        }
    }
}
