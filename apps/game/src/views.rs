//! One chase camera per local player.

use bevy::camera::Viewport;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::prelude::*;
use sim::KartId;

use crate::Screen;
use crate::race::{Driving, Show};
use crate::scenery;

const BACK: f32 = 5.4;
const ABOVE: f32 = 2.5;
const AHEAD: f32 = 4.0;
/// How quickly the camera comes behind the kart, per second.
const SWING: f32 = 5.0;
const FIELD: f32 = 1.05;
const BOOSTED_FIELD: f32 = 1.25;
/// Below this speed the direction of the movement says nothing.
const MOVING: f32 = 4.0;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Race), (scenery::build, spawn).in_set(Show))
        .add_systems(
            Update,
            (lay_out, scenery::move_karts, follow).run_if(resource_exists::<Driving>),
        );
}

/// Follows the kart of one local player.
#[derive(Component)]
pub struct View {
    pub kart: KartId,
    /// Among the views of this station.
    rank: usize,
    heading: f32,
}

/// Columns and rows for this many players.
pub fn cells(players: usize) -> UVec2 {
    match players {
        0..=1 => UVec2::new(1, 1),
        2 => UVec2::new(2, 1),
        3..=4 => UVec2::new(2, 2),
        5..=6 => UVec2::new(3, 2),
        7..=9 => UVec2::new(3, 3),
        _ => UVec2::new(4, 3),
    }
}

/// The pixels of one view, which leave no gap when the screen does not divide evenly.
pub fn cell(index: usize, players: usize, screen: UVec2) -> URect {
    let cells = cells(players);
    let at = UVec2::new(index as u32 % cells.x, index as u32 / cells.x);
    URect::from_corners(at * screen / cells, (at + UVec2::ONE) * screen / cells)
}

/// How a camera shows the race, whoever holds it.
pub(crate) fn lens() -> impl Bundle {
    (
        Camera3d::default(),
        Msaa::Sample4,
        Tonemapping::None,
        DebandDither::Disabled,
        Projection::from(PerspectiveProjection {
            fov: FIELD,
            ..default()
        }),
    )
}

pub(crate) fn spawn(mut commands: Commands, driving: Res<Driving>) {
    let shown = driving.views();
    let karts = driving.race().karts().enumerate();
    for (rank, (kart, state)) in karts
        .skip(shown.start)
        .take(shown.len())
        .map(|(i, k)| (i - shown.start, k))
    {
        commands.spawn((
            DespawnOnExit(Screen::Race),
            View {
                kart,
                rank,
                heading: state.body().heading,
            },
            lens(),
            Camera {
                order: rank as isize,
                ..default()
            },
        ));
    }
}

fn lay_out(mut views: Query<(&View, &mut Camera)>) {
    let players = views.iter().count();
    for (view, mut camera) in &mut views {
        let Some(screen) = camera.physical_target_size() else {
            continue;
        };
        let cell = cell(view.rank, players, screen);
        let current = camera.viewport.as_ref();
        if cell.is_empty()
            || current
                .is_some_and(|v| v.physical_position == cell.min && v.physical_size == cell.size())
        {
            continue;
        }
        camera.viewport = Some(Viewport {
            physical_position: cell.min,
            physical_size: cell.size(),
            ..default()
        });
    }
}

fn follow(
    driving: Res<Driving>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    mut views: Query<(&mut View, &mut Transform, &mut Projection)>,
) {
    let now = driving.race().tick();
    let settle = |rate: f32| 1.0 - (-rate * time.delta_secs()).exp();
    for (mut view, mut at, mut projection) in &mut views {
        let found = driving.between(fixed.overstep_fraction());
        let Some((_, kart, body)) = found.into_iter().find(|(id, ..)| *id == view.kart) else {
            continue;
        };
        // A drifting kart faces the inside of the turn, while the player looks where it goes.
        let wanted = if body.speed() > MOVING {
            body.velocity.x.atan2(-body.velocity.z)
        } else {
            body.heading
        };
        let away = (wanted - view.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        view.heading += away * settle(SWING);

        let forward = Vec3::new(view.heading.sin(), 0.0, -view.heading.cos());
        *at = Transform::from_translation(body.position - forward * BACK + Vec3::Y * ABOVE)
            .looking_at(body.position + forward * AHEAD + Vec3::Y * 0.6, Vec3::Y);
        if let Projection::Perspective(lens) = &mut *projection {
            let field = if kart.is_boosted(now) {
                BOOSTED_FIELD
            } else {
                FIELD
            };
            lens.fov += (field - lens.fov) * settle(4.0);
        }
    }
}
