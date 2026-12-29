//! What goes around a kart at rest, for whoever chooses one or its driver.

use std::f32::consts::TAU;
use std::time::Duration;

use bevy::prelude::*;
use sim::Vehicle;

use super::{Model, move_shadows};
use crate::sunlight::Shadows;
use crate::views::Arrange;

/// In seconds, there and back.
const SWING: f32 = 9.0;
/// To each side, in radians.
const WIDE: f32 = 0.45;
/// From the nose, where the driver and a side of the kart are both seen.
const FACING: f32 = 0.65;

/// A camera in front of a kart.
#[derive(Clone, Component, Debug, PartialEq)]
#[require(Transform)]
pub(crate) struct Turntable {
    /// On the grid.
    pub(crate) place: usize,
    pub(crate) vehicle: Vehicle,
    pub(crate) framing: Framing,
    /// Since this moment, or not at all.
    pub(crate) turns: Option<Duration>,
}

/// What fills the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Framing {
    Kart,
    Driver,
}

impl Framing {
    /// In the kart, this long after the start.
    pub(crate) fn eye(self, seconds: f32) -> Transform {
        let (target, away) = match self {
            Self::Kart => (Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 1.0, -5.1)),
            Self::Driver => (Vec3::new(0.0, 1.35, 0.45), Vec3::new(0.0, 0.45, -4.1)),
        };
        let angle = FACING + WIDE * (TAU * seconds / SWING).sin();
        let from = target + Quat::from_rotation_y(-angle) * away;
        Transform::from_translation(from).looking_at(target, Vec3::Y)
    }
}

/// Up and down, wide enough for the whole kart in a narrow picture.
fn field(ratio: f32) -> f32 {
    const NARROW: f32 = 1.15;
    let half = 17_f32.to_radians().tan();
    2.0 * (half * (NARROW / ratio).max(1.0)).atan()
}

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        turn.after(move_shadows)
            .in_set(Arrange)
            .run_if(resource_exists::<Shadows>),
    );
}

fn turn(
    time: Res<Time<Real>>,
    models: Query<(&Model, &Transform)>,
    mut cameras: Query<(&Turntable, &mut Transform, &mut Projection), Without<Model>>,
) {
    for (table, mut at, mut projection) in &mut cameras {
        let is_there = |model: &Model| (model.place, model.vehicle) == (table.place, table.vehicle);
        let Some((_, kart)) = models.iter().find(|(model, _)| is_there(model)) else {
            continue;
        };
        let turned = table
            .turns
            .map(|since| time.elapsed().saturating_sub(since));
        let seconds = turned.unwrap_or_default().as_secs_f32();
        at.set_if_neq(*kart * table.framing.eye(seconds));
        if let Projection::Perspective(lens) = &mut *projection {
            lens.fov = field(lens.aspect_ratio);
        }
    }
}
