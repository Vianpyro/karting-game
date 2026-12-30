//! Drives a kart from what a player could see. Nothing is remembered from one tick to the next, so
//! a bot can take any kart over at any time, and a station finds what the server decides.

mod items;
mod reflex;
mod road;
mod style;

use input::{DriveInput, DrivingMode, Pedal};
use sim::{Kart, KartId, Motion, Race};

use road::Road;
use style::Style;

pub use style::Styles;

/// A bot in the air stops its kart from turning faster than this, in radians per second.
const TUMBLES: f32 = 1.0;

/// What each kart is asked, a bot driving those nobody asks anything.
pub fn complete(race: &Race, asked: &[Option<DriveInput>]) -> Vec<DriveInput> {
    Styles::of_the_grid().complete(race, asked)
}

impl Styles {
    /// Like [`complete`], with these bots.
    pub fn complete(&self, race: &Race, asked: &[Option<DriveInput>]) -> Vec<DriveInput> {
        race.karts()
            .map(|(id, kart)| {
                let asked = asked.get(id.index()).copied().flatten();
                asked.unwrap_or_else(|| drive(race, id, kart, self.of(id)))
            })
            .collect()
    }
}

fn drive(race: &Race, id: KartId, kart: &Kart, style: Style) -> DriveInput {
    if kart.finished().is_some() {
        return DriveInput::default();
    }
    let tuning = race.tuning_of(id);
    if let Motion::OnGrid { .. } = kart.motion() {
        return reflex::start(-race.clock(), style.reaction, tuning);
    }
    let road = Road::seen_from(race, id, kart, style);
    let balances = style.driving == DrivingMode::Manual && road.is_balanced_by_braking();
    if let Motion::Airborne { .. } = kart.motion()
        && (balances || kart.body().spin.length() > TUMBLES)
    {
        return DriveInput {
            pedal: Pedal::Brake,
            driving: style.driving,
            ..DriveInput::default()
        };
    }
    let sight = road.sight();
    let turning = race.turning(id, sight.speed);
    let is_boosted = kart.is_boosted(race.tick());
    let driving = match kart.motion() {
        // Which holds the kart upright.
        Motion::Drifting { .. } => DrivingMode::Automatic,
        _ => style.driving,
    };
    DriveInput {
        driving,
        item: items::throw(race, id, kart, sight.bend),
        ..reflex::steer_and_push(sight, kart.motion(), is_boosted, turning, tuning)
    }
}
