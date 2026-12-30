//! Stations of every size against a room, through links that delay, lose and reorder.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use authority::{Courses, Lots, Room};
use input::{DriveInput, Pedal, Steer};
use prediction::{Prediction, Progress};
use protocol::pairing::StationKey;
use protocol::race::{MAX_DATAGRAM, decode, encode};
use protocol::room::{StageView, StationMessage};
use session::StationId;
use sim::{Governance, GridSize, Kart, Player, Race, Tuning, Vehicle, Wish};
use track::{Catalog, Drafts, Track};

/// Steps of the test clock per second, several for each tick.
const RATE: usize = 960;
const TICK: usize = RATE / 120;

#[derive(Clone, Copy)]
struct Quality {
    /// One way, in steps.
    delay: usize,
    jitter: usize,
    /// Out of 100.
    loss: u32,
}

const CABLE: Quality = Quality {
    delay: 1,
    jitter: 0,
    loss: 0,
};
/// 80 ms there and back, with 10 ms of jitter.
const INTERNET: Quality = Quality {
    delay: 34,
    jitter: 10,
    loss: 2,
};

struct Dice(u32);

impl Dice {
    fn roll(&mut self, sides: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % sides
    }
}

struct Link {
    quality: Quality,
    dice: Dice,
    flying: Vec<(usize, Vec<u8>)>,
}

impl Link {
    fn new(quality: Quality, seed: u32) -> Self {
        Self {
            quality,
            dice: Dice(seed),
            flying: Vec::new(),
        }
    }

    fn send(&mut self, now: usize, datagram: Vec<u8>) {
        assert!(datagram.len() <= MAX_DATAGRAM, "{} bytes", datagram.len());
        let Quality {
            delay,
            jitter,
            loss,
        } = self.quality;
        if self.dice.roll(100) >= loss {
            let late = self.dice.roll(jitter as u32 + 1) as usize;
            self.flying.push((now + delay + late, datagram));
        }
    }

    fn receive(&mut self, now: usize) -> Vec<Vec<u8>> {
        let arrived = self.flying.extract_if(.., |(at, _)| *at <= now);
        arrived.map(|(_, datagram)| datagram).collect()
    }
}

struct Station {
    id: StationId,
    prediction: Prediction,
    clock: f64,
    up: Link,
    down: Link,
    waited: usize,
    /// How far its own karts were moved by each state, away from other karts.
    corrections: Vec<f32>,
}

struct World {
    room: Room,
    stations: Vec<Station>,
    step: usize,
}

fn pilot(kart: &Kart, track: &Track, lane: usize) -> DriveInput {
    let across = (lane % 5) as f32 * 1.6 - 3.2;
    let aim = track.at(kart.progress().distance + 9.0).across(across) - kart.body().position;
    let facing = kart.body().facing();
    let error = (facing.x * aim.z - facing.z * aim.x).atan2(facing.x * aim.x + facing.z * aim.z);
    DriveInput {
        steer: Steer::new(error * 3.0),
        pedal: Pedal::Accelerate,
        ..DriveInput::default()
    }
}

fn alone(race: &Race, kart: usize) -> bool {
    let position = |index| race.karts().nth(index).unwrap().1.body().position;
    (0..race.grid().get())
        .filter(|other| *other != kart)
        .all(|other| position(other).distance(position(kart)) > 3.0)
}

impl World {
    /// Starts a race between stations with these numbers of players.
    fn new(players: &[u8], quality: Quality) -> Self {
        Self::with_bots(players, 1, quality)
    }

    /// Bots fill the grid up to this size.
    fn with_bots(players: &[u8], grid: usize, quality: Quality) -> Self {
        let courses = Courses::of(&Catalog::of_the_game(Drafts::Left).unwrap()).unwrap();
        let mut room = Room::new(&courses, Lots::new(1));
        let ids: Vec<_> = players
            .iter()
            .enumerate()
            .map(|(i, count)| {
                let id = room.enter(StationKey::new([i as u8; 16])).unwrap();
                // Alike, they would all drive side by side.
                let vehicle = |n| Vehicle::ALL[(i + usize::from(n)) % Vehicle::ALL.len()];
                let crew = (0..*count).map(|n| Player {
                    wish: Wish {
                        vehicle: Some(vehicle(n)),
                        ..Wish::default()
                    },
                    ..Player::default()
                });
                let crew = crew.collect();
                room.receive(id, StationMessage::Players(crew)).unwrap();
                id
            })
            .collect();
        let grid = GridSize::new(grid).unwrap();
        room.receive(ids[0], StationMessage::Grid(grid)).unwrap();
        let host = StationMessage::Govern(Governance::Host);
        room.receive(ids[0], host).unwrap();
        let cup = room.next().cup().clone();
        room.receive(ids[0], StationMessage::Start(cup)).unwrap();
        let stations = ids.into_iter().enumerate().map(|(i, id)| Station {
            id,
            prediction: prediction(&room, id),
            clock: 0.0,
            up: Link::new(quality, 2 * i as u32 + 1),
            down: Link::new(quality, 2 * i as u32 + 2),
            waited: 0,
            corrections: Vec::new(),
        });
        Self {
            stations: stations.collect(),
            room,
            step: 0,
        }
    }

    fn run(&mut self, seconds: usize) {
        for _ in 0..seconds * RATE {
            self.advance();
        }
    }

    fn advance(&mut self) {
        let now = self.step;
        self.step += 1;
        for station in &mut self.stations {
            for datagram in station.up.receive(now) {
                self.room.drive(station.id, &decode(&datagram).unwrap());
            }
        }
        if now.is_multiple_of(TICK) {
            self.room.tick();
        }
        for station in &mut self.stations {
            if now.is_multiple_of(2 * TICK) {
                let state = self.room.state(station.id).unwrap();
                station.down.send(now, encode(&state));
            }
            station.advance(now);
        }
    }

    fn server(&self) -> Race {
        let mut race = self.stations[0].prediction.race().clone();
        let state = self.room.state(self.stations[0].id).unwrap();
        race.restore(&state.snapshot).unwrap();
        race
    }
}

fn prediction(room: &Room, station: StationId) -> Prediction {
    let StageView::Race(view) = room.view(station).unwrap().stage else {
        panic!("the race is on");
    };
    let track = Arc::new(Track::parse(&view.track).unwrap());
    let first = usize::from(view.first);
    Prediction::new(
        view.id,
        Race::new(track, view.grid, Tuning::default(), sim::Items::PutAway),
        first..first + usize::from(view.karts),
    )
}

impl Station {
    fn own(&self) -> Vec<Kart> {
        let karts = self.prediction.race().karts().map(|(_, kart)| *kart);
        let own = self.prediction.karts();
        karts.skip(own.start).take(own.len()).collect()
    }

    fn advance(&mut self, now: usize) {
        for datagram in self.down.receive(now) {
            let before = self.own();
            self.prediction
                .receive(&decode(&datagram).unwrap())
                .unwrap();
            let moved = before.iter().zip(self.own()).zip(self.prediction.karts());
            let race = self.prediction.race();
            self.corrections.extend(
                moved
                    .filter(|(_, kart)| alone(race, *kart) && race.clock() > 1.0)
                    .map(|((a, b), _)| a.body().position.distance(b.body().position)),
            );
        }
        self.clock += self.prediction.speed() / TICK as f64;
        if self.clock >= 1.0 {
            self.clock -= 1.0;
            let race = self.prediction.race();
            let inputs = self.own().into_iter().zip(self.prediction.karts());
            let inputs: Vec<_> = inputs
                .map(|(kart, lane)| Some(pilot(&kart, race.track(), lane)))
                .collect();
            if self.prediction.drive(&inputs) == Progress::Waiting {
                self.waited += 1;
            }
        }
        if now.is_multiple_of(2 * TICK)
            && let Some(inputs) = self.prediction.outgoing()
        {
            self.up.send(now, encode(&inputs));
        }
    }
}

#[test]
fn screens_of_every_size_play_together() {
    for players in [&[9, 1][..], &[2, 1, 2, 4], &[10], &[1; 10], &[1, 0, 3]] {
        let mut world = World::new(players, INTERNET);
        world.run(7);
        let mut next = 0;
        for (station, count) in world.stations.iter().zip(players) {
            let karts = station.prediction.karts();
            assert_eq!(karts, next..next + usize::from(*count));
            next = karts.end;
            assert_eq!(station.waited, 0, "{players:?}");
        }
        let server = world.server();
        assert_eq!(server.grid().get(), next);
        for (_, kart) in server.karts() {
            assert!(kart.progress().laps == 0, "every kart has left the grid");
        }
    }
}

#[test]
fn driving_over_the_internet_is_not_corrected() {
    let mut world = World::new(&[2, 1, 2, 4], INTERNET);
    world.run(15);
    let mut corrections: Vec<_> = world
        .stations
        .iter()
        .flat_map(|s| s.corrections.clone())
        .collect();
    assert!(corrections.len() > 1000, "{}", corrections.len());
    corrections.sort_by(f32::total_cmp);
    let worst = corrections[corrections.len() * 99 / 100];
    assert!(worst < 0.1, "{worst} m");
}

#[test]
fn a_station_leads_the_server_by_little_more_than_the_link() {
    for (quality, most) in [(CABLE, 8), (INTERNET, 18)] {
        let mut world = World::new(&[1, 1], quality);
        world.run(6);
        let server = world.server().tick();
        for station in &world.stations {
            let lead = station.prediction.race().tick().since(server);
            assert!((1..=most).contains(&lead), "{lead} ticks");
        }
    }
}

#[test]
fn a_cut_station_waits_and_finds_its_race_again() {
    let mut world = World::new(&[1, 1], INTERNET);
    world.run(5);
    let cut = Quality {
        loss: 100,
        ..INTERNET
    };
    world.stations[1].up.quality = cut;
    world.stations[1].down.quality = cut;
    world.run(2);
    let gone = &world.stations[1];
    assert!(gone.waited > 0);
    assert!(gone.prediction.is_waiting() && !world.stations[0].prediction.is_waiting());
    let speed = |world: &World, kart| world.server().karts().nth(kart).unwrap().1.body().speed();
    assert!(speed(&world, 1) > 15.0, "a bot drives it");

    world.stations[1].up.quality = INTERNET;
    world.stations[1].down.quality = INTERNET;
    world.run(4);
    world.stations[1].corrections.clear();
    let waited = world.stations[1].waited;
    world.run(1);
    let back = &world.stations[1];
    assert_eq!(back.waited, waited);
    let lead = back.prediction.race().tick().since(world.server().tick());
    assert!((1..=18).contains(&lead), "{lead} ticks");
    assert!(back.corrections.iter().all(|c| *c < 0.1));
}

#[test]
fn the_picture_does_not_jump_when_a_state_arrives() {
    let mut world = World::new(&[1, 1], INTERNET);
    world.run(5);
    let shown = |station: &Station| -> Vec<_> {
        let bodies = station.prediction.between(1.0);
        bodies.map(|(_, _, body)| body.position).collect()
    };
    let mut last = shown(&world.stations[0]);
    for _ in 0..3 * RATE {
        world.advance();
        let now = shown(&world.stations[0]);
        for (a, b) in last.iter().zip(&now) {
            assert!(a.distance(*b) < 0.5, "{} m in one step", a.distance(*b));
        }
        last = now;
    }
}

#[test]
fn what_each_kart_is_asked_is_known() {
    let mut world = World::new(&[1, 1], CABLE);
    let braking = DriveInput {
        pedal: Pedal::Brake,
        ..DriveInput::default()
    };
    let prediction = &mut world.stations[0].prediction;
    assert!(matches!(
        prediction.drive(&[Some(braking)]),
        Progress::Ran(_)
    ));
    assert_eq!(prediction.asked()[0], braking);
    world.run(2);
    let other = world.stations[0].prediction.asked()[1];
    assert_eq!(other.pedal, Pedal::Accelerate);
}

/// How far each state moves the karts of the bots, away from the others.
#[test]
fn a_station_drives_the_bots_as_the_server_does() {
    let mut world = World::with_bots(&[1], 4, INTERNET);
    world.run(3);
    for _ in 0..8 * RATE {
        let now = world.step;
        let station = &mut world.stations[0];
        let bodies = |station: &Station| -> Vec<_> {
            let karts = station.prediction.race().karts();
            karts.map(|(_, kart)| kart.body().position).collect()
        };
        let before = bodies(station);
        for datagram in station.down.receive(now) {
            let state = decode(&datagram).unwrap();
            station.prediction.receive(&state).unwrap();
        }
        let after = bodies(station);
        for (bot, (a, b)) in before.iter().zip(after).enumerate().skip(1) {
            let moved = a.distance(b);
            assert!(
                moved < 0.05 || !alone(station.prediction.race(), bot),
                "bot {bot} moved by {moved} m"
            );
        }
        world.advance();
    }
}
