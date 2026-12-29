//! From what a bot sees to what it does with its hands.

use input::{Button, DriveInput, Pedal, Steer};
use sim::{Drifter, Motion, Side, Tuning, Turning};

/// A bot starts to drift in a turn that takes this share of what its wheels can do.
const DRIFT_FROM: f32 = 0.75;
/// It holds the drift until the road asks for no more than this share.
const DRIFT_UNTIL: f32 = 0.45;
/// Above the speed a turn allows by this share, it brakes instead of letting the kart slow down.
const TOO_FAST: f32 = 1.1;

/// Turns are in radians per second, positive to the right.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sight {
    pub(crate) speed: f32,
    /// The turn that leads the kart back to its line.
    pub(crate) turn: f32,
    /// How fast the road turns.
    pub(crate) bend: f32,
    /// The speed that the next turns allow.
    pub(crate) fastest: f32,
}

/// `reaction` is 1.0 for a driver who presses drift as early as the boost allows.
pub(crate) fn start(seconds_left: f32, reaction: f32, tuning: &Tuning) -> DriveInput {
    DriveInput {
        pedal: Pedal::Accelerate,
        drift: button(seconds_left <= reaction * tuning.start_window),
        ..DriveInput::default()
    }
}

pub(crate) fn steer_and_push(
    sight: Sight,
    motion: Motion,
    is_boosted: bool,
    turning: Turning,
    tuning: &Tuning,
) -> DriveInput {
    let drift = drift(sight, motion, turning);
    let steer = match (drift, motion) {
        (Some(side), Motion::Drifting { .. }) => {
            side.towards(turning.steers_drift(side.towards(sight.turn)))
        }
        (Some(side), _) => side.towards(1.0),
        (None, _) => {
            let upright = sight.turn.clamp(-turning.upright, turning.upright);
            let fastest = match motion {
                Motion::Drifting {
                    by: Drifter::Kart, ..
                } => turning.alone,
                _ => turning.rolling,
            };
            upright / fastest
        }
    };
    // Slower, a kart that runs wide comes back to its line with less room.
    let grip = match drift {
        Some(_) => 1.0,
        None => (turning.rolling.min(turning.upright) / sight.turn.abs()).min(1.0),
    };
    // Below this speed, the wheels turn no further.
    let slowed = (sight.speed * grip).max(tuning.full_lock_speed);
    let allowed = sight.fastest.min(slowed);
    DriveInput {
        steer: Steer::new(steer),
        pedal: pedal(sight.speed, allowed, is_boosted),
        drift: button(drift.is_some()),
        ..DriveInput::default()
    }
}

fn pedal(speed: f32, allowed: f32, is_boosted: bool) -> Pedal {
    if speed <= allowed {
        Pedal::Accelerate
    } else if is_boosted || speed > allowed * TOO_FAST {
        // Releasing the accelerator does not stop a boost.
        Pedal::Brake
    } else {
        Pedal::Coast
    }
}

/// The side to drift to.
fn drift(Sight { turn, bend, .. }: Sight, motion: Motion, turning: Turning) -> Option<Side> {
    // Shares of what the wheels can do, towards the side of the drift.
    let shares = |side: Side| {
        (
            side.towards(bend) / turning.rolling,
            side.towards(turn) / turning.rolling,
        )
    };
    if let Motion::Drifting { side, .. } = motion {
        let (bend, turn) = shares(side);
        return (bend > DRIFT_UNTIL && turn > 0.0).then_some(side);
    }
    let side = if bend < 0.0 { Side::Left } else { Side::Right };
    let (bend, turn) = shares(side);
    (bend > DRIFT_FROM || bend > DRIFT_UNTIL && turn > 1.0).then_some(side)
}

fn button(pressed: bool) -> Button {
    if pressed { Button::Down } else { Button::Up }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use sim::{Charge, Values};

    use super::*;

    const ROAD: Sight = Sight {
        speed: 20.0,
        turn: 0.0,
        bend: 0.0,
        fastest: 25.0,
    };

    fn drifting(side: Side) -> Motion {
        Motion::Drifting {
            side,
            charge: Charge::default(),
            by: Drifter::Player,
        }
    }

    /// Wheels turn by 2 radians per second, and a drift by 1.5 to 2.5.
    fn act(sight: Sight, motion: Motion) -> DriveInput {
        let turning = Turning {
            rolling: 2.0,
            upright: 4.0,
            alone: 3.0,
            drift: 2.0,
            tighter: 0.5,
            wider: 0.5,
        };
        steer_and_push(sight, motion, false, turning, &Tuning::default())
    }

    fn has_drift(sight: Sight, motion: Motion) -> bool {
        act(sight, motion).drift == Button::Down
    }

    #[test]
    fn a_start_is_pressed_by_reaction() {
        let tuning = Tuning::new(Values {
            start_window: 0.4,
            ..Values::default()
        });
        let tuning = tuning.unwrap();
        for (left, reaction, drift) in [
            (0.39, 1.0, Button::Down),
            (0.41, 1.0, Button::Up),
            (0.25, 0.5, Button::Up),
            (0.15, 0.5, Button::Down),
        ] {
            let input = start(left, reaction, &tuning);
            assert_eq!((input.pedal, input.drift), (Pedal::Accelerate, drift));
        }
    }

    #[test]
    fn a_kart_that_drifts_alone_is_steered_less() {
        let motion = Motion::Drifting {
            side: Side::Right,
            charge: Charge::default(),
            by: Drifter::Kart,
        };
        let input = act(Sight { turn: 1.5, ..ROAD }, motion);
        assert_eq!((input.steer.get(), input.drift), (0.5, Button::Up));
    }

    #[test]
    fn wheels_turn_as_much_as_needed() {
        for (turn, steer) in [(0.0, 0.0), (1.0, 0.5), (-0.5, -0.25), (3.0, 1.0)] {
            let input = act(Sight { turn, ..ROAD }, Motion::Rolling);
            assert_eq!((input.steer.get(), input.drift), (steer, Button::Up));
        }
    }

    #[test]
    fn a_turn_that_would_tip_the_kart_is_held_back() {
        let turning = Turning {
            rolling: 2.0,
            upright: 1.0,
            alone: 3.0,
            drift: 2.0,
            tighter: 0.5,
            wider: 0.5,
        };
        let sight = Sight { turn: 1.8, ..ROAD };
        let tuning = Tuning::default();
        let input = steer_and_push(sight, Motion::Rolling, false, turning, &tuning);
        assert_eq!((input.steer.get(), input.pedal), (0.5, Pedal::Brake));
    }

    #[test]
    fn a_drift_is_steered_around_its_own_turn() {
        for side in [Side::Left, Side::Right] {
            let steer = |turn: f32| {
                let sight = Sight {
                    turn: side.towards(turn),
                    bend: side.towards(1.8),
                    ..ROAD
                };
                side.towards(act(sight, drifting(side)).steer.get())
            };
            assert_eq!([2.0, 2.25, 1.75, 0.1].map(steer), [0.0, 0.5, -0.5, -1.0]);
        }
    }

    #[test]
    fn a_drift_starts_in_a_sharp_turn_or_when_running_wide() {
        for side in [Side::Left, Side::Right] {
            let starts = |bend: f32, turn: f32| {
                let (bend, turn) = (side.towards(bend), side.towards(turn));
                let sight = Sight { turn, bend, ..ROAD };
                let input = act(sight, Motion::Rolling);
                let is_down = input.drift == Button::Down;
                assert!(!is_down || input.steer.get() == side.towards(1.0));
                is_down
            };
            assert!(starts(1.6, 0.0) && !starts(1.4, 0.0));
            assert!(starts(1.0, 2.1) && !starts(1.0, 1.9));
            assert!(!starts(0.8, 2.1) && !starts(1.0, -2.1));
        }
    }

    #[test]
    fn a_drift_lasts_as_long_as_the_road_turns_to_its_side() {
        for side in [Side::Left, Side::Right] {
            let holds = |bend: f32, turn: f32| {
                let (bend, turn) = (side.towards(bend), side.towards(turn));
                has_drift(Sight { turn, bend, ..ROAD }, drifting(side))
            };
            assert!(holds(1.0, 0.1) && !holds(0.8, 0.1));
            assert!(!holds(1.0, -0.1) && !holds(-1.0, 0.1));
        }
    }

    #[test]
    fn the_pedal_follows_the_speed_allowed() {
        for (speed, is_boosted, wanted) in [
            (20.0, false, Pedal::Accelerate),
            (21.5, false, Pedal::Coast),
            (23.0, false, Pedal::Brake),
            (21.0, true, Pedal::Brake),
            (19.0, true, Pedal::Accelerate),
        ] {
            assert_eq!(pedal(speed, 20.0, is_boosted), wanted, "{speed}");
        }
        let fast = Sight {
            fastest: 19.0,
            ..ROAD
        };
        assert_eq!(act(fast, Motion::Rolling).pedal, Pedal::Coast);
        assert_eq!(act(ROAD, Motion::Rolling).pedal, Pedal::Accelerate);
    }

    #[test]
    fn a_kart_that_cannot_turn_enough_slows_down() {
        let pedal = |turn| act(Sight { turn, ..ROAD }, Motion::Rolling).pedal;
        let expected = [Pedal::Accelerate, Pedal::Coast, Pedal::Brake];
        assert_eq!([1.9, 2.1, 2.5].map(pedal), expected);
        assert_eq!([-1.9, -2.1, -2.5].map(pedal), expected);
        let sight = Sight {
            turn: 2.4,
            bend: 1.8,
            ..ROAD
        };
        let input = act(sight, drifting(Side::Right));
        assert_eq!(input.pedal, Pedal::Accelerate, "a drift turns more");
    }
}
