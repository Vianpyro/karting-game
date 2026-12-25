//! Drives a kart from what a player could see. Nothing is remembered from one tick to the next, so
//! a bot can take any kart over at any time, and a station finds what the server decides.

mod reflex;
mod road;
mod style;

use input::DriveInput;
use sim::{Kart, KartId, Motion, Race};

use road::Road;
use style::Style;

/// What each kart is asked, a bot driving those nobody asks anything.
pub fn complete(race: &Race, asked: &[Option<DriveInput>]) -> Vec<DriveInput> {
    race.karts()
        .map(|(id, kart)| {
            let asked = asked.get(id.index()).copied().flatten();
            asked.unwrap_or_else(|| drive(race, id, kart))
        })
        .collect()
}

fn drive(race: &Race, id: KartId, kart: &Kart) -> DriveInput {
    if kart.finished().is_some() {
        return DriveInput::default();
    }
    let (style, tuning) = (Style::of(id), race.tuning());
    if let Motion::OnGrid { .. } = kart.motion() {
        return reflex::start(-race.clock(), style.reaction, tuning);
    }
    let sight = Road::seen_from(race, id, kart, style).sight();
    reflex::steer_and_push(sight, kart.motion(), kart.is_boosted(race.tick()), tuning)
}
