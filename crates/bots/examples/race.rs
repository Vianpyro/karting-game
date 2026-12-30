//! Shows how bots drive a track: `cargo run --release -p bots --example race -- tracks/house.toml`.

use std::error::Error;
use std::sync::Arc;

use sim::{Event, GridSize, Kart, KartEvent, Motion, Race, Slot, TICKS_PER_SECOND, Tuning};
use track::{GRID_PLACES, Track, Way};

const LONGEST: u32 = 300 * TICKS_PER_SECOND;

#[derive(Clone, Copy, Default)]
struct Tally {
    falls: u32,
    boosts: u32,
    verge: u32,
    air: u32,
    forks: u32,
    found: u32,
    hits: u32,
}

fn main() -> Result<(), Box<dyn Error>> {
    let file = std::env::args().nth(1).ok_or("which track?")?;
    let karts = match std::env::args().nth(2) {
        Some(karts) => karts.parse()?,
        None => GRID_PLACES,
    };
    let track = Arc::new(Track::parse(&std::fs::read_to_string(file)?)?);
    let grid = GridSize::new(karts).ok_or("from one to ten karts")?;
    let mut race = Race::new(track, grid, Tuning::default(), sim::Items::Out);
    let mut tallies = vec![Tally::default(); karts];
    let mut contacts = 0;
    while race.karts().any(|(_, kart)| kart.finished().is_none()) && race.tick().count() < LONGEST {
        let inputs = bots::complete(&race, &[]);
        let earlier: Vec<_> = race.karts().map(|(_, kart)| *kart).collect();
        for event in race.step(|kart| inputs[kart.index()]) {
            match event {
                Event::Kart(kart, KartEvent::Fell) => tallies[kart.index()].falls += 1,
                Event::Kart(kart, KartEvent::Boosted(_)) => tallies[kart.index()].boosts += 1,
                Event::Contact { .. } => contacts += 1,
                Event::Kart(..) => {}
            }
        }
        for ((id, kart), before) in race.karts().zip(earlier) {
            let tally = &mut tallies[id.index()];
            let place = race
                .track()
                .place(kart.body().position, kart.progress().spot());
            let road = race.track().at(place.spot());
            let is_beside = place.offset.abs() > road.half_width;
            tally.verge += u32::from(is_beside && kart.finished().is_none());
            tally.air += u32::from(matches!(kart.motion(), Motion::Airborne { .. }));
            tally.forks +=
                u32::from(before.progress().way == Way::Lap && kart.progress().way != Way::Lap);
            let holds = |kart: &Kart| matches!(kart.bag.slot, Slot::Holding(_));
            tally.found += u32::from(!holds(&before) && holds(kart));
            let spins = |kart: &Kart| matches!(kart.motion(), Motion::SpunOut { .. });
            tally.hits += u32::from(!spins(&before) && spins(kart));
        }
    }
    for (kart, tally) in race.ranking().into_iter().map(|k| (k, tallies[k.index()])) {
        let time = race.kart(kart).and_then(|k| race.time_of(k));
        println!(
            "kart {:2}: {:6.2} s, {} falls, {:2} boosts, {:4.1} s on the verge, {:4.1} s in the air, {} forks, {:2} items, {} hits",
            kart.index() + 1,
            time.unwrap_or(f32::NAN),
            tally.falls,
            tally.boosts,
            tally.verge as f32 / TICKS_PER_SECOND as f32,
            tally.air as f32 / TICKS_PER_SECOND as f32,
            tally.forks,
            tally.found,
            tally.hits,
        );
    }
    println!("{contacts} contacts");
    Ok(())
}
