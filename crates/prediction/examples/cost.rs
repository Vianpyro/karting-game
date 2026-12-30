//! Measures V-0002 and V-0011: `cargo run --release -p prediction --example cost`.

use std::error::Error;
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use authority::{Courses, Lots, Room};
use input::{DriveInput, Pedal, Steer};
use prediction::Prediction;
use protocol::pairing::StationKey;
use protocol::race::MAX_LEAD;
use protocol::room::{StageView, StationMessage};
use sim::{Governance, GridSize, Player, Race, TICKS_PER_SECOND, Tuning};
use track::{Catalog, Drafts, Track};

const HOUSE: &str = include_str!("../../../tracks/house.toml");
const KARTS: u8 = 10;
const SECONDS: usize = 60;

fn asked(tick: usize, kart: usize) -> DriveInput {
    let phase = (tick / 40 + kart * 3) % 8;
    DriveInput {
        steer: Steer::new((phase as f32 - 3.5) / 8.0),
        pedal: Pedal::Accelerate,
        ..DriveInput::default()
    }
}

fn show(what: &str, mut costs: Vec<Duration>) {
    costs.sort();
    let at = |part: usize| costs.get(costs.len() * part / 1000).copied();
    println!(
        "{what}: median {:?}, 99 % {:?}, 99.9 % {:?}",
        at(500).unwrap_or_default(),
        at(990).unwrap_or_default(),
        at(999).unwrap_or_default()
    );
}

fn main() -> Result<(), Box<dyn Error>> {
    let ticks = SECONDS * TICKS_PER_SECOND as usize;
    let track = Arc::new(Track::parse(HOUSE)?);
    let grid = GridSize::new(KARTS.into()).ok_or("ten karts fit")?;

    let mut race = Race::new(track.clone(), grid, Tuning::default(), sim::Items::PutAway);
    let mut costs = Vec::with_capacity(ticks);
    for tick in 0..ticks {
        let start = Instant::now();
        black_box(race.step(|kart| asked(tick, kart.index())));
        costs.push(start.elapsed());
    }
    show("one tick of ten karts", costs);

    let mut race = Race::new(track.clone(), grid, Tuning::default(), sim::Items::PutAway);
    let mut costs = Vec::with_capacity(ticks);
    for _ in 0..ticks {
        let start = Instant::now();
        let inputs = black_box(bots::complete(&race, &[]));
        costs.push(start.elapsed());
        race.step(|kart| inputs[kart.index()]);
    }
    show("ten bots", costs);

    show(
        "a state received, 29 ticks replayed",
        replays(KARTS, &track)?,
    );
    show("the same with nine bots", replays(1, &track)?);
    Ok(())
}

/// Plays a race where this many players share a station, and bots drive the other karts.
fn replays(players: u8, track: &Arc<Track>) -> Result<Vec<Duration>, Box<dyn Error>> {
    let ticks = SECONDS * TICKS_PER_SECOND as usize;
    let courses = Courses::of(&Catalog::of_the_game(Drafts::Left)?)?;
    let mut room = Room::new(&courses, Lots::new(1));
    let station = room.enter(StationKey::new([0; 16]))?;
    let crew = vec![Player::default(); players.into()];
    room.receive(station, StationMessage::Players(crew))?;
    room.receive(station, StationMessage::Govern(Governance::Host))?;
    let cup = room.next().cup().clone();
    room.receive(station, StationMessage::Start(cup))?;
    let Some(StageView::Race(view)) = room.view(station).map(|view| view.stage) else {
        return Err("the race is on".into());
    };
    let race = Race::new(
        track.clone(),
        view.grid,
        Tuning::default(),
        sim::Items::PutAway,
    );
    let mut prediction = Prediction::new(view.id, race, 0..players.into());
    let mut costs = Vec::with_capacity(ticks);
    for tick in 0..ticks {
        let players: Vec<_> = (0..players.into())
            .map(|kart| Some(asked(tick, kart)))
            .collect();
        prediction.drive(&players);
        if tick + 1 < MAX_LEAD {
            continue;
        }
        if let Some(inputs) = prediction.outgoing() {
            room.drive(station, &inputs);
        }
        room.tick();
        let state = room.state(station).ok_or("the race goes on")?;
        let start = Instant::now();
        prediction.receive(&state)?;
        costs.push(start.elapsed());
    }
    Ok(costs)
}
