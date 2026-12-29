//! Keeps a camera on the side of the walls where its kart is.

use bevy::prelude::*;
use sound::{Solid, Space};
use track::Track;

/// Between a camera and the closest surface. The corners of what it draws first are 0.2 m away.
const MARGIN: f32 = 0.3;

/// Where a camera may be around the track of the set.
#[derive(Resource)]
pub(crate) struct Clearance(Space);

impl Clearance {
    pub(crate) fn new(track: &Track) -> Self {
        let solids = shapes::solids(track).into_iter().map(|solid| Solid {
            half: solid.half + MARGIN,
            ..solid
        });
        Self(Space::new(solids.collect()))
    }

    /// How much of the way from a kart to a camera is free, from 0 to 1.
    pub(crate) fn share(&self, kart: Vec3, eye: Vec3) -> f32 {
        let way = eye - kart;
        let length = way.length();
        let hit = self.0.hit(kart, way.normalize_or(Vec3::Y), length);
        hit.map_or(1.0, |hit| hit.away / length)
    }
}
