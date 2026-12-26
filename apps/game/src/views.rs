//! One chase camera per local player.

use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::image::ImageSampler;
use bevy::light::cluster::{ClusterConfig, GlobalClusterSettings};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::render::view::NoIndirectDrawing;
use sim::KartId;

use crate::Screen;
use crate::direct::{self, Direct};
use crate::race::{Driving, Show};
use crate::{scenery, sunlight};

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
    app.add_plugins((sunlight::plugin, direct::plugin))
        .add_systems(Startup, keep_lights_unsorted)
        .add_systems(OnEnter(Screen::Race), (scenery::build, spawn).in_set(Show))
        .add_systems(
            Update,
            (
                lay_out,
                (scenery::move_karts, scenery::move_shadows).chain(),
                follow,
            )
                .run_if(resource_exists::<Driving>),
        );
}

/// The graphics card would sort the lights in every view, and the sun is the only one.
fn keep_lights_unsorted(settings: Option<ResMut<GlobalClusterSettings>>) {
    if let Some(mut settings) = settings {
        settings.gpu_clustering = None;
    }
}

/// Follows the kart of one local player.
#[derive(Component)]
pub struct View {
    pub kart: KartId,
    /// Among the views of this station.
    rank: usize,
    heading: f32,
}

/// Where a view is on the screen.
#[derive(Clone, Copy, Component, Default, PartialEq)]
pub struct Place {
    /// In pixels of the screen.
    pub area: URect,
    /// Pixels of the screen in one logical pixel.
    pub scale: f32,
}

/// The camera that draws on the screen, which is the view itself when it is alone.
#[derive(Component)]
struct Front;

/// Shows the picture of a view on the screen.
#[derive(Component)]
struct Tile(Entity);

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
        // Listing what to draw on the graphics card pays off with thousands of objects.
        NoIndirectDrawing,
        // The sun, the only light, reaches everything.
        ClusterConfig::Single,
        Msaa::Sample4,
        Tonemapping::None,
        DebandDither::Disabled,
        Projection::from(PerspectiveProjection {
            fov: FIELD,
            ..default()
        }),
    )
}

pub(crate) fn spawn(
    mut commands: Commands,
    driving: Res<Driving>,
    mut images: ResMut<Assets<Image>>,
) {
    let view = |rank: usize, kart: KartId, heading| {
        (
            DespawnOnExit(Screen::Race),
            View {
                kart,
                rank,
                heading,
            },
            Place::default(),
            Direct,
            lens(),
            Camera {
                order: rank as isize,
                ..default()
            },
        )
    };
    let shown = driving.views();
    let karts = driving.race().karts().skip(shown.start).take(shown.len());
    let karts: Vec<_> = karts.map(|(id, k)| (id, k.body().heading)).collect();
    if let [(kart, heading)] = karts[..] {
        commands.spawn((view(0, kart, heading), Front));
        return;
    }
    // Each view has its own picture, because the antialiasing of a view is worked out on the whole
    // of what it draws on, viewport or not.
    let front = commands
        .spawn((
            DespawnOnExit(Screen::Race),
            Front,
            Direct,
            Camera2d,
            Msaa::Off,
            Camera {
                order: karts.len() as isize,
                ..default()
            },
        ))
        .id();
    for (rank, (kart, heading)) in karts.into_iter().enumerate() {
        let picture = images.add(Image {
            data: None,
            copy_on_resize: false,
            sampler: ImageSampler::nearest(),
            ..Image::new_target_texture(1, 1, TextureFormat::Rgba8UnormSrgb, None)
        });
        let target = RenderTarget::Image(picture.clone().into());
        let view = commands.spawn((view(rank, kart, heading), target)).id();
        commands.spawn((
            DespawnOnExit(Screen::Race),
            Tile(view),
            UiTargetCamera(front),
            ImageNode::new(picture),
        ));
    }
}

fn lay_out(
    front: Single<&Camera, With<Front>>,
    mut views: Query<(&View, &mut Place, &mut RenderTarget)>,
    mut tiles: Query<(&Tile, &mut Node)>,
    mut images: ResMut<Assets<Image>>,
) {
    let (Some(screen), Some(scale)) = (front.physical_target_size(), front.target_scaling_factor())
    else {
        return;
    };
    let players = views.iter().count();
    for (view, mut place, target) in &mut views {
        let area = cell(view.rank, players, screen);
        if !area.is_empty() && place.set_if_neq(Place { area, scale }) && players > 1 {
            resize(target, *place, &mut images);
        }
    }
    for (tile, mut node) in &mut tiles {
        if let Ok((_, place, _)) = views.get(tile.0) {
            let at = place.area.as_rect();
            let logical = |pixels: f32| px(pixels / place.scale.max(f32::EPSILON));
            node.set_if_neq(Node {
                position_type: PositionType::Absolute,
                left: logical(at.min.x),
                top: logical(at.min.y),
                width: logical(at.width()),
                height: logical(at.height()),
                ..default()
            });
        }
    }
}

fn resize(mut target: Mut<RenderTarget>, place: Place, images: &mut Assets<Image>) {
    let RenderTarget::Image(ImageRenderTarget {
        handle,
        scale_factor,
    }) = &mut *target
    else {
        return;
    };
    *scale_factor = place.scale;
    if let Some(mut picture) = images.get_mut(&*handle) {
        picture.resize(Extent3d {
            width: place.area.width(),
            height: place.area.height(),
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
