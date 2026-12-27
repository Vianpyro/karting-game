//! Every number that decides how driving feels. Metres, seconds and radians.

use std::ops::{Deref, RangeInclusive};

use thiserror::Error;

/// Half of the room a kart takes against another.
pub const KART_RADIUS: f32 = 0.8;
/// A kart further below the surface passes under the road.
pub const ROAD_THICKNESS: f32 = 0.6;

pub(crate) const COUNTDOWN: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Metres,
    Seconds,
    Speed,
    Acceleration,
    /// Radians per second.
    TurnRate,
    PerSecond,
    Share,
}

/// One value of a [`Tuning`], for whatever lists, edits or saves them all.
#[derive(Debug)]
pub struct Knob {
    pub name: &'static str,
    pub help: &'static str,
    pub unit: Unit,
    pub range: RangeInclusive<f32>,
    pub get: fn(&Values) -> f32,
    pub set: fn(&mut Values, f32),
}

impl PartialEq for Knob {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

macro_rules! values {
    ($($(#[doc = $help:literal])+ $name:ident: $unit:ident = $default:literal, $low:literal..=$high:literal;)*) => {
        /// Any numbers. Only a [`Tuning`] can be driven with.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Values {
            $($(#[doc = $help])+ pub $name: f32,)*
        }

        impl Default for Values {
            fn default() -> Self {
                Self { $($name: $default,)* }
            }
        }

        pub const KNOBS: &[Knob] = &[$(Knob {
            name: stringify!($name),
            help: concat!($($help),+),
            unit: Unit::$unit,
            range: $low..=$high,
            get: |values| values.$name,
            set: |values, value| values.$name = value,
        },)*];
    };
}

// Rates stay well under the 120 ticks of a second, or the movement would oscillate.
values! {
    /// Drift pressed this long before the start, or less, and still held, gives a boost.
    start_window: Seconds = 0.5, 0.0..=3.0;
    /// Length of the boost given at the start.
    start_boost: Seconds = 1.0, 0.0..=5.0;

    /// Speed reached on the road.
    top_speed: Speed = 25.0, 5.0..=60.0;
    /// Speed reached backwards.
    reverse_speed: Speed = 6.0, 0.0..=30.0;
    /// Speed reached next to the road.
    verge_speed: Speed = 11.0, 1.0..=60.0;
    /// Speed reached during a boost.
    boost_speed: Speed = 33.0, 5.0..=80.0;

    /// Strongest push of the engine.
    engine: Acceleration = 13.0, 1.0..=100.0;
    /// Strongest push during a boost.
    boost_engine: Acceleration = 45.0, 1.0..=200.0;
    /// Slowing without any pedal, strongly enough to choose a speed by releasing the accelerator.
    rolling_drag: Acceleration = 10.0, 0.0..=50.0;
    /// Slowing when braking, or when above the speed the ground allows.
    brake: Acceleration = 32.0, 1.0..=200.0;
    /// How sharply the speed settles on its target.
    settle: PerSecond = 1.6, 0.1..=30.0;

    /// Turning with the wheels fully turned.
    turn: TurnRate = 1.15, 0.1..=6.0;
    /// Below this speed a kart turns proportionally less, and not at all when stopped.
    full_turn_speed: Speed = 7.0, 0.5..=30.0;
    /// How quickly the front wheels follow the driver.
    turn_response: PerSecond = 10.0, 0.5..=60.0;
    /// How quickly a kart stops sliding sideways.
    grip: PerSecond = 9.0, 0.1..=60.0;

    /// Turning of a drift without steering.
    drift_turn: TurnRate = 1.15, 0.1..=6.0;
    /// Added when steering into the drift, removed when steering out.
    drift_range: TurnRate = 0.75, 0.0..=6.0;
    /// The grip during a drift.
    drift_grip: PerSecond = 3.5, 0.1..=60.0;
    /// Speed needed to start a drift.
    drift_start_speed: Speed = 12.0, 0.0..=60.0;
    /// Under this speed, a drift ends and its charge is lost.
    drift_keep_speed: Speed = 8.0, 0.0..=60.0;
    /// Share of the steering needed to start a drift.
    drift_start_steer: Share = 0.25, 0.0..=0.95;

    /// Drift needed for the small boost.
    small_charge: Seconds = 0.9, 0.05..=10.0;
    /// Drift needed for the large boost.
    large_charge: Seconds = 2.0, 0.05..=20.0;
    /// Length of the small boost.
    small_boost: Seconds = 0.6, 0.0..=5.0;
    /// Length of the large boost.
    large_boost: Seconds = 1.3, 0.0..=10.0;

    /// Distance from the centre of a pad at which it acts.
    pad_reach: Metres = 1.6, 0.1..=5.0;
    /// Length of the boost of a pad.
    pad_boost: Seconds = 0.9, 0.0..=5.0;

    /// Downward pull.
    gravity: Acceleration = 28.0, 1.0..=100.0;
    /// Turning in the air.
    air_turn: TurnRate = 0.5, 0.0..=6.0;
    /// The wheels still hold the road at this height above it.
    suspension: Metres = 0.25, 0.01..=2.0;
    /// Height lost under the road before the kart is put back.
    fall: Metres = 5.0, 1.0..=50.0;
    /// Wait before driving again after a fall.
    respawn: Seconds = 1.2, 0.0..=10.0;

    /// Share of the closing speed given back by a contact.
    bounce: Share = 0.5, 0.0..=1.0;
}

#[derive(Clone, Debug, PartialEq, Error)]
pub enum TuningError {
    #[error("{name} must be between {} and {}, not {value}", range.start(), range.end())]
    OutOfRange {
        name: &'static str,
        value: f32,
        range: RangeInclusive<f32>,
    },
    #[error("{lower} may not be above {upper}")]
    WrongOrder {
        lower: &'static str,
        upper: &'static str,
    },
}

/// Values a race can run with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tuning(Values);

impl Tuning {
    /// The closest values that each knob allows. Their order is up to the caller.
    pub(crate) fn within(mut values: Values) -> Self {
        for knob in KNOBS {
            let value = (knob.get)(&values);
            (knob.set)(
                &mut values,
                value.clamp(*knob.range.start(), *knob.range.end()),
            );
        }
        Self(values)
    }

    pub fn new(values: Values) -> Result<Self, TuningError> {
        for knob in KNOBS {
            let value = (knob.get)(&values);
            if !knob.range.contains(&value) {
                return Err(TuningError::OutOfRange {
                    name: knob.name,
                    value,
                    range: knob.range.clone(),
                });
            }
        }
        let Values {
            verge_speed,
            top_speed,
            boost_speed,
            drift_keep_speed,
            drift_start_speed,
            small_charge,
            large_charge,
            small_boost,
            large_boost,
            ..
        } = values;
        for (lower, upper, ordered) in [
            ("verge_speed", "top_speed", verge_speed <= top_speed),
            ("top_speed", "boost_speed", top_speed <= boost_speed),
            (
                "drift_keep_speed",
                "drift_start_speed",
                drift_keep_speed <= drift_start_speed,
            ),
            ("small_charge", "large_charge", small_charge <= large_charge),
            ("small_boost", "large_boost", small_boost <= large_boost),
        ] {
            if !ordered {
                return Err(TuningError::WrongOrder { lower, upper });
            }
        }
        Ok(Self(values))
    }
}

impl Deref for Tuning {
    type Target = Values;

    fn deref(&self) -> &Values {
        &self.0
    }
}
