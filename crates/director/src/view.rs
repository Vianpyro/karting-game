use glam::Vec3;
use track::Sample;

/// The middle of a kart, above the road.
const MIDDLE: f32 = 0.6;
/// Metres of road across the picture that a camera beside it keeps around its kart.
const FRAMED: f32 = 10.0;
/// In radians, from one side of the picture to the other.
const NARROWEST: f32 = 0.3;
const WIDEST: f32 = 1.1;
const CARRIED: f32 = 0.95;
/// Slower than this, the way a kart moves tells nothing, in metres per second.
const MOVING: f32 = 3.0;

/// Where a race is seen from. It always turns to the kart it follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Carried(Mount),
    /// At a place found for this shot.
    Standing(Stand, Vec3),
}

/// A camera that goes with its kart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mount {
    /// As its player sees it.
    Behind,
    Ahead,
    Left,
    Right,
    Above,
}

/// How high a camera stands beside the road.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    Kerb,
    Bank,
    Crane,
}

impl Mount {
    pub(crate) const ALL: [Self; 5] = [
        Self::Behind,
        Self::Ahead,
        Self::Left,
        Self::Right,
        Self::Above,
    ];

    /// Forward, to the right and up, from the kart.
    fn offset(self) -> Vec3 {
        match self {
            Self::Behind => Vec3::new(-5.4, 0.0, 2.5),
            Self::Ahead => Vec3::new(5.0, 1.0, 1.4),
            Self::Left => Vec3::new(1.8, -5.4, 1.6),
            Self::Right => Vec3::new(1.8, 5.4, 1.6),
            Self::Above => Vec3::new(-5.0, 2.0, 8.0),
        }
    }
}

impl Stand {
    pub(crate) const ALL: [Self; 3] = [Self::Kerb, Self::Bank, Self::Crane];

    /// From the edge of the road, and above it.
    fn offset(self) -> (f32, f32) {
        match self {
            Self::Kerb => (2.0, 0.9),
            Self::Bank => (6.0, 3.0),
            Self::Crane => (8.0, 9.0),
        }
    }

    /// On each side of the road.
    pub(crate) fn places(self, road: &Sample) -> [Vec3; 2] {
        let (aside, above) = self.offset();
        [-1.0, 1.0].map(|side| road.across(side * (road.half_width + aside)) + Vec3::Y * above)
    }
}

impl View {
    /// How many looks there are.
    pub(crate) const LOOKS: usize = Mount::ALL.len() + Stand::ALL.len();

    /// Two views with the same number look alike.
    pub(crate) fn look(self) -> usize {
        match self {
            Self::Carried(mount) => mount as usize,
            Self::Standing(stand, _) => Mount::ALL.len() + stand as usize,
        }
    }

    /// Where the camera is when its kart is on this point of the road and goes this way.
    pub fn eye(self, kart: Vec3, forward: Vec3) -> Vec3 {
        match self {
            Self::Carried(mount) => {
                let [ahead, right, up] = mount.offset().to_array();
                kart + forward * ahead + forward.cross(Vec3::Y) * right + Vec3::Y * up
            }
            Self::Standing(_, place) => place,
        }
    }

    /// From one side of the picture to the other, in radians, with its kart this far.
    pub fn field(self, away: f32) -> f32 {
        match self {
            Self::Carried(_) => CARRIED,
            Self::Standing(..) => {
                let field = 2.0 * (0.5 * FRAMED / away).atan();
                field.clamp(NARROWEST, WIDEST)
            }
        }
    }
}

/// What a camera turns to, for a kart on this point of the road.
pub fn middle(kart: Vec3) -> Vec3 {
    kart + Vec3::Y * MIDDLE
}

/// The way something goes over the ground, or this one when it hardly moves.
pub(crate) fn heading(velocity: Vec3, facing: Vec3) -> Vec3 {
    let flat = velocity.with_y(0.0);
    if flat.length() > MOVING {
        flat.normalize()
    } else {
        facing
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::at_rest;

    #[test]
    fn a_carried_camera_keeps_its_place_around_the_kart() {
        let kart = Vec3::new(10.0, 2.0, -5.0);
        let from = |mount, forward| View::Carried(mount).eye(kart, forward) - kart;
        let behind = from(Mount::Behind, Vec3::NEG_Z);
        assert!((behind - Vec3::new(0.0, 2.5, 5.4)).length() < 1e-5);
        for forward in [Vec3::NEG_Z, Vec3::X, Vec3::new(0.6, 0.0, 0.8)] {
            let right = forward.cross(Vec3::Y);
            assert!(from(Mount::Ahead, forward).dot(forward) > 4.0);
            assert!(from(Mount::Left, forward).dot(right) < -4.0);
            assert!(from(Mount::Right, forward).dot(right) > 4.0);
            let above = from(Mount::Above, forward);
            assert!(above.y > 7.0 && above.dot(forward) < -4.0);
        }
    }

    #[test]
    fn a_standing_camera_is_past_both_edges_of_the_road() {
        let race = at_rest(&[20.0]);
        let road = race.track().at(20.0);
        for stand in Stand::ALL {
            let places = stand.places(&road);
            let aside = places.map(|place| (place - road.position).dot(road.right));
            assert!(aside[0] < -road.half_width - 1.0 && aside[1] > road.half_width + 1.0);
            for place in places {
                assert!(place.y > road.position.y + 0.5);
                let view = View::Standing(stand, place);
                assert_eq!(view.eye(Vec3::ZERO, Vec3::X), place);
            }
            assert!(aside[1] < road.half_width + 10.0, "{stand:?}");
        }
        let heights = Stand::ALL.map(|stand| stand.places(&road)[0].y);
        assert!(heights.is_sorted_by(|a, b| a + 1.0 < *b), "{heights:?}");
    }

    #[test]
    fn a_camera_turns_to_the_body_of_the_kart() {
        let away = middle(Vec3::new(10.0, 2.0, -5.0)) - Vec3::new(10.0, 2.0, -5.0);
        assert_eq!((away.x, away.z), (0.0, 0.0));
        assert!((0.3..1.0).contains(&away.y));
    }

    #[test]
    fn a_standing_camera_zooms_on_what_is_far() {
        let field = |away| View::Standing(Stand::Bank, Vec3::ZERO).field(away);
        assert!((field(10.0) - 2.0 * 0.5_f32.atan()).abs() < 1e-5);
        assert!(field(20.0) < field(10.0));
        assert_eq!([field(1.0), field(50.0)], [WIDEST, NARROWEST]);
    }

    #[test]
    fn a_kart_goes_where_it_moves_or_else_where_it_faces() {
        let drifting = Vec3::new(8.0, 5.0, 0.0);
        assert_eq!(heading(drifting, Vec3::NEG_Z), Vec3::X);
        assert_eq!(heading(Vec3::X * 0.5, Vec3::NEG_Z), Vec3::NEG_Z);
    }

    #[test]
    fn each_look_has_its_number() {
        let mounts = Mount::ALL.map(View::Carried);
        let stands = Stand::ALL.map(|stand| View::Standing(stand, Vec3::ZERO));
        let looks: Vec<_> = mounts.into_iter().chain(stands).map(View::look).collect();
        assert_eq!(looks, (0..View::LOOKS).collect::<Vec<_>>());
    }
}
