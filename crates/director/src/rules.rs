//! Every value the rhythm of the pictures depends on.

/// Seconds between two decisions, in ticks of the race.
pub(crate) const BEAT: i64 = 12;

/// No kart is seen beyond, in metres.
pub(crate) const REACH: f32 = 55.0;
/// A kart no further than this counts fully.
pub(crate) const NEAR: f32 = 14.0;

/// What a kart is worth when nothing happens to it.
pub(crate) const PRESENCE: f32 = 0.4;
/// How far a neighbour makes a kart worth watching, in metres.
pub(crate) const COMPANY: f32 = 8.0;
/// Of the next best kart in the picture, compared with the one before it.
pub(crate) const SHARE: f32 = 0.5;

pub(crate) const OVERTAKING: f32 = 1.0;
pub(crate) const OVERTAKEN: f32 = 0.5;
pub(crate) const FALL: f32 = 1.0;
pub(crate) const CONTACT: f32 = 0.6;
pub(crate) const BOOST: f32 = 0.4;
pub(crate) const DRIFT: f32 = 0.3;
pub(crate) const JUMP: f32 = 0.2;
/// What happens to one kart counts for no more than this.
pub(crate) const MOST_ACTION: f32 = 2.0;
/// Seconds in which an action fades.
pub(crate) const ACTION_FADES: f32 = 3.0;
/// Two karts further apart along the road do not overtake one another, in metres.
pub(crate) const DUEL: f32 = 25.0;

/// Seconds of being seen that make a kart or a camera stale.
pub(crate) const TIRES: f32 = 2.5;
/// Cameras behind the karts all look alike, and still tire this much more slowly.
pub(crate) const BEHIND_LASTS: f32 = 3.0;
/// Seconds in which having been seen is forgotten.
pub(crate) const FORGOTTEN: f32 = 45.0;

/// Seconds. Only losing its kart ends a shot sooner.
pub(crate) const SHORTEST: f32 = 2.5;
pub(crate) const LONGEST: f32 = 8.0;
/// How many times more another shot must be worth to end the shortest one.
pub(crate) const DEAREST_CUT: f32 = 12.0;
/// Seconds a kart must be expected to stay in the picture for a shot of it to begin.
pub(crate) const EXPECTED: f32 = 3.5;
/// A smaller change of side on the same kart looks like a jump, in degrees.
pub(crate) const LEAST_TURN: f32 = 30.0;
/// Karts speed up out of turns, so a kart is expected to go this much faster than it does.
pub(crate) const FASTER: f32 = 1.25;
/// Nor slower than this share of the top speed, even after a contact.
pub(crate) const LEAST_SPEED: f32 = 0.6;
/// In metres, kept from the end of the reach when guessing where a kart will be.
pub(crate) const MARGIN: f32 = 4.0;
