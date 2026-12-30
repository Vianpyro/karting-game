#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::thread;

use bots::Styles;
use sim::{Entrant, Grid, Quality, Race, Tuning, Vehicle};
use track::Track;

const HOUSE: &str = include_str!("../../../tracks/house.toml");
const RACES: u16 = 24;

/// Mean time of a whole race alone on the track, over the same drivers for each vehicle.
fn time(track: &Arc<Track>, vehicle: Vehicle) -> f32 {
    let times = (0..RACES).map(|seed| {
        let usual = Entrant::of_place(0);
        let grid = Grid::try_from(vec![Entrant { vehicle, ..usual }]).unwrap();
        let mut race = Race::new(track.clone(), grid, Tuning::default(), sim::Items::PutAway);
        let kart = race.grid().kart(0).unwrap();
        let styles = Styles::drawn(seed);
        loop {
            if let Some(time) = race.time_of(race.kart(kart).unwrap()) {
                return time;
            }
            assert!(race.clock() < 200.0, "{vehicle:?} never finishes");
            let inputs = styles.complete(&race, &[]);
            race.step(|kart| inputs[kart.index()]);
        }
    });
    times.sum::<f32>() / f32::from(RACES)
}

#[test]
fn no_vehicle_is_simply_better() {
    let track = Arc::new(Track::parse(HOUSE).unwrap());
    let times: Vec<_> = thread::scope(|scope| {
        let track = &track;
        let races = Vehicle::ALL.iter();
        let races: Vec<_> = races
            .map(|vehicle| scope.spawn(|| time(track, *vehicle)))
            .collect();
        races.into_iter().map(|race| race.join().unwrap()).collect()
    });
    let mean = times.iter().sum::<f32>() / times.len() as f32;
    for (vehicle, time) in Vehicle::ALL.iter().zip(&times) {
        let points = Quality::ALL.map(|quality| vehicle.character().points(quality));
        println!(
            "{vehicle:?} {points:?}: {time:.2} s, {:+.2} %",
            100.0 * (time / mean - 1.0)
        );
    }
    // Bots stay on the road, where nothing makes up for the points spent off it.
    for time in &times {
        assert!((time / mean - 1.0).abs() < 0.02, "{times:?}");
    }
}
