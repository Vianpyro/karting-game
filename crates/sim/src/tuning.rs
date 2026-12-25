//! Every number that decides how driving feels. Metres, seconds and radians.

/// Half of the room a kart takes against another.
pub const KART_RADIUS: f32 = 0.8;

pub(crate) const COUNTDOWN: f32 = 3.0;
/// Drift pressed this long before the start, or less, and still held, gives a boost.
pub(crate) const START_WINDOW: f32 = 0.5;
pub(crate) const START_BOOST: f32 = 1.0;

pub(crate) const TOP_SPEED: f32 = 25.0;
pub(crate) const REVERSE_SPEED: f32 = 6.0;
pub(crate) const VERGE_SPEED: f32 = 11.0;
pub(crate) const BOOST_SPEED: f32 = 33.0;

pub(crate) const ENGINE: f32 = 13.0;
pub(crate) const BOOST_ENGINE: f32 = 45.0;
/// Strong enough to choose a speed by releasing the accelerator.
pub(crate) const ROLLING_DRAG: f32 = 10.0;
pub(crate) const BRAKE: f32 = 32.0;
/// How sharply the speed settles on its target, per second.
pub(crate) const SETTLE: f32 = 1.6;

pub(crate) const TURN: f32 = 1.15;
/// Below this speed a kart turns proportionally less, and not at all when stopped.
pub(crate) const FULL_TURN_SPEED: f32 = 7.0;
/// How quickly the front wheels follow the driver, per second.
pub(crate) const TURN_RESPONSE: f32 = 10.0;
pub(crate) const GRIP: f32 = 9.0;

pub(crate) const DRIFT_TURN: f32 = 1.15;
/// Added when steering into the drift, removed when steering out.
pub(crate) const DRIFT_RANGE: f32 = 0.75;
pub(crate) const DRIFT_GRIP: f32 = 3.5;
pub(crate) const DRIFT_START_SPEED: f32 = 12.0;
pub(crate) const DRIFT_KEEP_SPEED: f32 = 8.0;
pub(crate) const DRIFT_START_STEER: f32 = 0.25;

pub(crate) const SMALL_CHARGE: f32 = 0.9;
pub(crate) const LARGE_CHARGE: f32 = 2.0;
pub(crate) const SMALL_BOOST: f32 = 0.6;
pub(crate) const LARGE_BOOST: f32 = 1.3;

pub(crate) const PAD_REACH: f32 = 1.6;
pub(crate) const PAD_BOOST: f32 = 0.9;

pub(crate) const GRAVITY: f32 = 28.0;
pub(crate) const AIR_TURN: f32 = 0.5;
/// The wheels still hold the road at this height above it.
pub(crate) const SUSPENSION: f32 = 0.25;
/// A kart further below the surface passes under the road.
pub(crate) const ROAD_THICKNESS: f32 = 0.6;
pub(crate) const FALL: f32 = 5.0;
pub(crate) const RESPAWN: f32 = 1.2;

/// Share of the closing speed given back by a contact.
pub(crate) const BOUNCE: f32 = 0.5;
