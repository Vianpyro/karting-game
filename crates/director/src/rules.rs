//! Every value the rhythm of the pictures depends on.

/// Between two decisions, in ticks of the race.
pub(crate) const BEAT: u32 = 12;
/// Between two moments that a shot is judged on, in ticks.
pub(crate) const STRIDE: usize = 30;
/// Moments of the future that a shot is judged on. They cover three seconds and a half.
pub(crate) const MOMENTS: usize = 14;
/// Of these, those in which a shot has to show its kart to begin.
pub(crate) const LEAST_MOMENTS: usize = 11;

/// No kart is seen beyond, in metres.
pub(crate) const REACH: f32 = 55.0;
/// A kart no further than this counts fully.
pub(crate) const NEAR: f32 = 14.0;
/// A kart this close to a camera would go through it, in metres.
pub(crate) const TOUCH: f32 = 1.8;
/// A camera that turns more than this between two moments only shows a blur, in radians.
pub(crate) const WHIP: f32 = 0.6;

/// A kart put back on the road jumps further than this between two moments, in metres.
pub(crate) const LEAP: f32 = 15.0;

/// How many times more a shot is worth when it follows a player who accelerates by hand.
pub(crate) const BY_HAND: f32 = 1.15;
/// What a kart is worth when nothing happens to it.
pub(crate) const PRESENCE: f32 = 0.2;
/// How far a neighbour makes a kart worth watching, in metres.
pub(crate) const COMPANY: f32 = 8.0;
/// Of the next best kart in the picture, compared with the one before it.
pub(crate) const SHARE: f32 = 0.7;

pub(crate) const OVERTAKING: f32 = 1.0;
pub(crate) const OVERTAKEN: f32 = 0.5;
pub(crate) const FALL: f32 = 1.0;
pub(crate) const CONTACT: f32 = 0.6;
pub(crate) const BOOST: f32 = 0.4;
pub(crate) const DRIFT: f32 = 0.3;
pub(crate) const JUMP: f32 = 0.2;
/// What happens to one kart in a shot counts for no more than this.
pub(crate) const MOST_ACTION: f32 = 3.0;
/// Two karts further apart along the road do not overtake one another, in metres.
pub(crate) const DUEL: f32 = 25.0;

/// Seconds of being seen that make a kart stale.
pub(crate) const KART_TIRES: f32 = 2.5;
/// The same for a look, which can serve again sooner on another kart.
pub(crate) const LOOK_TIRES: f32 = 10.0;
/// Seconds in which having been seen is forgotten.
pub(crate) const FORGOTTEN: f32 = 45.0;

/// Seconds.
pub(crate) const SHORTEST: f32 = 2.5;
pub(crate) const LONGEST: f32 = 8.0;
/// How many times more another shot must be worth to end the shortest one.
pub(crate) const DEAREST_CUT: f32 = 30.0;
/// A smaller change of side on the same kart looks like a jump, in degrees.
pub(crate) const LEAST_TURN: f32 = 30.0;

/// Seconds for which a kart that has finished is still worth a shot.
pub(crate) const LINGER: f32 = 2.0;
