//! Drives a kart from what a player could see. Nothing is remembered from one tick to the next, so
//! a bot can take any kart over at any time, and a station finds what the server decides.

mod road;
mod style;

use input::{Button, DriveInput, Pedal, Steer};
use sim::{Kart, KartId, Motion, Race, Side, Tuning};

use road::Road;
use style::Style;

/// A bot starts to drift in a turn that takes this share of what its wheels can do.
const DRIFT_FROM: f32 = 0.75;
/// It holds the drift until the turn asks for no more than this share.
const DRIFT_UNTIL: f32 = 0.45;
/// Above the speed a turn allows by this share, it brakes instead of letting the kart slow down.
const TOO_FAST: f32 = 1.1;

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
        return DriveInput {
            pedal: Pedal::Accelerate,
            drift: button(-race.clock() <= style.reaction * tuning.start_window),
            ..DriveInput::default()
        };
    }
    let road = Road::seen_from(race, id, kart, style);
    let turn = road.turn_to_line();
    let drift = drift(kart.motion(), road.bend(), turn, tuning);
    let steer = match (drift, kart.motion()) {
        (Some(side), Motion::Drifting { .. }) => {
            (turn - sign(side) * tuning.drift_turn) / tuning.drift_range.max(f32::EPSILON)
        }
        (Some(side), _) => sign(side),
        (None, _) => turn / tuning.turn,
    };
    let speed = kart.body().speed();
    // Slower, it comes back to its line with less room.
    let allowed = match drift {
        None if turn.abs() > tuning.turn => road.fastest().min(speed * tuning.turn / turn.abs()),
        _ => road.fastest(),
    };
    DriveInput {
        steer: Steer::new(steer),
        pedal: if speed <= allowed {
            Pedal::Accelerate
        } else if speed > allowed * TOO_FAST || kart.is_boosted(race.tick()) {
            // Releasing the accelerator does not stop a boost.
            Pedal::Brake
        } else {
            Pedal::Coast
        },
        drift: button(drift.is_some()),
        item: None,
    }
}

/// The side to drift to. `bend` is how fast the road turns and `turn` how fast the kart has to, in
/// radians per second.
fn drift(motion: Motion, bend: f32, turn: f32, tuning: &Tuning) -> Option<Side> {
    if let Motion::Drifting { side, .. } = motion {
        let is_useful = bend * sign(side) > DRIFT_UNTIL * tuning.turn && turn * sign(side) > 0.0;
        return is_useful.then_some(side);
    }
    let side = if bend < 0.0 { Side::Left } else { Side::Right };
    let wheels = tuning.turn;
    let is_sharp = bend.abs() > DRIFT_FROM * wheels;
    let is_wide = bend.abs() > DRIFT_UNTIL * wheels && turn * sign(side) > wheels;
    (is_sharp || is_wide).then_some(side)
}

fn sign(side: Side) -> f32 {
    match side {
        Side::Left => -1.0,
        Side::Right => 1.0,
    }
}

fn button(pressed: bool) -> Button {
    if pressed { Button::Down } else { Button::Up }
}
