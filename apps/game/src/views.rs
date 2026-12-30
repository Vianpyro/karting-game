//! One chase camera per local player.

use bevy::camera::Viewport;
use bevy::camera::visibility::RenderLayers;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::light::cluster::{ClusterConfig, GlobalClusterSettings};
use bevy::prelude::*;
use bevy::render::view::NoIndirectDrawing;
use director::Mount;
use sim::{Body, Kart, KartId, Motion};
use track::Track;

use crate::Screen;
use crate::board::Boards;
use crate::clearance::Clearance;
use crate::direct::{self, Direct};
use crate::headlights::{self, Dimmer};
pub(crate) use crate::layout::cell;
use crate::layout::field;
use crate::matter;
use crate::on_screen::OnScreen;
use crate::race::{Driving, Follow, Happened, Show};
use crate::scenery::effects::Effects;
use crate::set::{self, Stage};
use crate::settings::Settings;
use crate::spectate::Picture;
use crate::sunlight::{self, Shadows};
use crate::table::Table;
use crate::{engine, particles, scenery};

const AHEAD: f32 = 4.0;
/// How quickly the camera comes behind the kart, per second.
const SWING: f32 = 5.0;
/// How much of the slope of the road the camera takes. The rest shows how steep it is.
const LEAN: f32 = 0.75;
/// How quickly it goes back to its place once nothing is in the way, per second.
const RETURN: f32 = 3.0;
/// Below this speed the direction of the movement says nothing.
const MOVING: f32 = 4.0;

pub fn plugin(app: &mut App) {
    app.add_plugins((
        sunlight::plugin,
        direct::plugin,
        matter::plugin,
        particles::plugin,
        scenery::showroom::plugin,
        scenery::turntable::plugin,
    ))
    .init_resource::<Settings>()
    .init_resource::<Dimmer>()
    .init_resource::<Stage>()
    .init_resource::<Effects>()
    .add_message::<Happened>()
    .add_systems(Startup, keep_lights_unsorted)
    .add_systems(
        OnEnter(Screen::Race),
        (set::complete, spawn).chain().in_set(Show),
    )
    .add_systems(
        Update,
        set::prepare.before(Follow).run_if(
            in_state(Screen::Lobby)
                .and_then(resource_exists::<Table>)
                .and_then(engine::first_screen_is_drawn),
        ),
    )
    .add_systems(
        Update,
        (
            (lay_out, headlights::dim).run_if(resource_exists::<Driving>),
            follow,
            (
                set::complete.run_if(resource_exists::<Driving>),
                set::unveil,
                (
                    scenery::seat_karts,
                    scenery::move_karts,
                    scenery::speed::tell,
                    scenery::effects::throw,
                    scenery::items::play,
                    scenery::pads::roll,
                    scenery::paint_karts,
                    scenery::wheels::roll,
                    scenery::move_shadows,
                )
                    .chain()
                    .run_if(resource_exists::<Shadows>),
            )
                .chain(),
        )
            .in_set(Arrange),
    );
}

/// The graphics card would sort the lights in every view, and the sun is the only one.
fn keep_lights_unsorted(settings: Option<ResMut<GlobalClusterSettings>>) {
    if let Some(mut settings) = settings {
        settings.gpu_clustering = None;
    }
}

/// What one local player sees.
#[derive(Component)]
pub struct View {
    /// Theirs.
    pub kart: KartId,
    pub(crate) sight: Sight,
    /// Among the views of this station.
    pub(crate) rank: usize,
}

impl View {
    /// The kart in the middle of the picture.
    pub(crate) fn shown(&self) -> KartId {
        match self.sight {
            Sight::Own => self.kart,
            Sight::Film(kart) => kart,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sight {
    Own,
    /// Another one, once theirs has finished.
    Film(KartId),
}

/// A camera that follows a kart.
#[derive(Component, Debug, PartialEq)]
pub(crate) struct Chase {
    kart: KartId,
    from: director::View,
    heading: f32,
    /// Of the road along the heading, in radians. None until the kart was seen once.
    slope: Option<f32>,
    /// From 0 to 1, how much of a boost the field of view shows.
    rush: f32,
    /// How far it is on the way from the kart to its place, from 0 to 1.
    share: f32,
}

impl Chase {
    /// As a player sees their own kart.
    pub(crate) const BEHIND: director::View = director::View::Carried(Mount::Behind);

    pub(crate) fn behind(kart: KartId, body: &Body) -> Self {
        Self::from(Self::BEHIND, kart, body)
    }

    pub(crate) fn is(&self, from: director::View, kart: KartId) -> bool {
        self.from == from && self.kart == kart
    }

    pub(crate) fn is_behind(&self) -> bool {
        self.from == Self::BEHIND
    }

    /// Closer to the kart at once when something would hide it, then back little by little.
    fn keep_in_sight(&mut self, free: f32, settled: f32) -> f32 {
        self.share = free.min(self.share + (1.0 - self.share) * settled);
        self.share
    }

    pub(crate) fn from(view: director::View, kart: KartId, body: &Body) -> Self {
        Self {
            kart,
            from: view,
            heading: body.heading(),
            slope: None,
            rush: 0.0,
            share: 1.0,
        }
    }
}

/// What only the view of this rank shows. The first layer is for everyone.
pub(crate) const fn layer_of(rank: usize) -> usize {
    rank + 1
}

/// Places the karts and the cameras. Whatever chooses the race on screen comes before.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub(crate) struct Arrange;

/// How a camera shows the race, whoever holds it.
pub fn lens() -> impl Bundle {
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
            fov: field(16.0 / 9.0, 0.0),
            ..default()
        }),
    )
}

pub(crate) fn spawn(mut commands: Commands, driving: Res<Driving>) {
    let shown = driving.views();
    let karts = driving.race().karts().skip(shown.start).take(shown.len());
    for (rank, (kart, state)) in karts.enumerate() {
        commands.spawn((
            DespawnOnExit(Screen::Race),
            View {
                kart,
                sight: Sight::Own,
                rank,
            },
            Chase::behind(kart, state.body()),
            Direct,
            lens(),
            RenderLayers::from_layers(&[0, layer_of(rank)]),
            Camera {
                order: rank as isize,
                ..default()
            },
        ));
    }
}

/// Draws a whole race once below everything else, in the format of the window.
pub(crate) fn rehearsal() -> impl Bundle {
    /// High enough to have every track in sight.
    const HEIGHT: f32 = 500.0;
    (
        Direct,
        lens(),
        RenderLayers::from_layers(&[0, layer_of(0)]),
        Camera {
            order: -1,
            ..default()
        },
        Transform::from_xyz(0.0, HEIGHT, 0.0).looking_to(Vec3::NEG_Y, Vec3::NEG_Z),
    )
}

pub(crate) fn lay_out(
    picture: Option<Res<Picture>>,
    mut views: Query<(&View, &mut Camera)>,
    mut boards: Query<&mut Camera, (With<Boards>, Without<View>)>,
) {
    let players = views.iter().count();
    // The first view is alone while it grows out of the menu.
    let is_growing = views.iter().any(|(_, view)| view.sub_camera_view.is_some());
    // A view alone fills the screen by itself.
    if players < 2 || is_growing {
        return;
    }
    let is_whole = picture.is_some_and(|picture| *picture == Picture::Whole);
    let show = |mut camera: Mut<Camera>, is_active| {
        if camera.is_active != is_active {
            camera.is_active = is_active;
        }
    };
    boards.iter_mut().for_each(|camera| show(camera, !is_whole));
    for (view, mut camera) in &mut views {
        show(camera.reborrow(), !is_whole || view.rank == 0);
        if is_whole {
            if camera.viewport.is_some() {
                camera.viewport = None;
            }
            continue;
        }
        let Some(screen) = camera.physical_target_size() else {
            continue;
        };
        let area = cell(view.rank, players, screen);
        if !area.is_empty() && camera.physical_viewport_rect() != Some(area) {
            camera.viewport = Some(Viewport {
                physical_position: area.min,
                physical_size: area.size(),
                ..default()
            });
        }
    }
}

/// A drifting kart faces the inside of the turn, while the player looks where it goes.
/// None for one that tumbles on the spot, whose nose would make the camera turn around.
fn course(motion: Motion, body: &Body) -> Option<f32> {
    let (tumbles, speed) = match motion {
        Motion::Airborne { .. } | Motion::Stranded { .. } => {
            (true, body.velocity.with_y(0.0).length())
        }
        _ => (false, body.speed()),
    };
    if speed > MOVING {
        Some(body.velocity.x.atan2(-body.velocity.z))
    } else {
        (!tumbles).then(|| body.heading())
    }
}

/// That of the road, since a kart that tumbles would turn the picture with it.
fn slope(track: &Track, kart: &Kart, position: Vec3, forward: Vec3) -> f32 {
    let place = track.place(position, kart.progress().spot());
    let up = track.at(place.spot()).up();
    (-up.dot(forward)).atan2(up.y)
}

/// Behind a kart that goes `forward` over the ground, on a road that climbs by `slope`. `share` tells
/// how much of the way there is free, from the kart to this place.
fn chase(position: Vec3, forward: Vec3, slope: f32, share: impl FnOnce(Vec3) -> f32) -> Transform {
    let turn = Quat::from_axis_angle(forward.cross(Vec3::Y), slope * LEAN);
    let eye = Chase::BEHIND.eye(position, forward);
    let eye = position + turn * (eye - position);
    let middle = director::middle(position);
    let aim = middle + turn * forward * AHEAD;
    Transform::from_translation(middle.lerp(eye, share(eye))).looking_at(aim, Vec3::Y)
}

fn follow(
    on_screen: OnScreen,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    clearance: Option<Res<Clearance>>,
    mut views: Query<(&mut Chase, &mut Transform, &mut Projection)>,
) {
    let Some(seen) = on_screen.seen() else { return };
    let now = seen.race().tick();
    let settle = |rate: f32| 1.0 - (-rate * time.delta_secs()).exp();
    for (mut view, mut at, mut projection) in &mut views {
        let found = seen.between(fixed.overstep_fraction());
        let Some((_, kart, body)) = found.into_iter().find(|(id, ..)| *id == view.kart) else {
            continue;
        };
        let away = (course(kart.motion(), &body).unwrap_or(view.heading) - view.heading
            + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        view.heading += away * settle(SWING);

        let forward = Vec3::new(view.heading.sin(), 0.0, -view.heading.cos());
        let eye = view.from.eye(body.position, forward);
        let middle = director::middle(body.position);
        if !view.is_behind() {
            *at = Transform::from_translation(eye).looking_at(middle, Vec3::Y);
            if let Projection::Perspective(lens) = &mut *projection {
                let across = view.from.field(eye.distance(middle));
                lens.fov = 2.0 * ((0.5 * across).tan() / lens.aspect_ratio).atan();
            }
            continue;
        }
        let wanted = slope(seen.race().track(), kart, body.position, forward);
        let before = view.slope.unwrap_or(wanted);
        let slope = before + (wanted - before) * settle(SWING);
        view.slope = Some(slope);
        *at = chase(body.position, forward, slope, |eye| {
            let free = clearance.as_ref().map_or(1.0, |c| c.share(middle, eye));
            view.keep_in_sight(free, settle(RETURN))
        });
        if let Projection::Perspective(lens) = &mut *projection {
            let rush = if kart.is_boosted(now) { 1.0 } else { 0.0 };
            view.rush += (rush - view.rush) * settle(4.0);
            lens.fov = field(lens.aspect_ratio, view.rush);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;

    use sim::{GridSize, Race, Tuning};
    use sound::Solid;

    use super::*;

    #[test]
    fn the_camera_stays_above_the_road_and_out_of_the_walls() {
        let source = include_str!("../../../tracks/coaster.toml");
        let track = Arc::new(Track::parse(source).unwrap());
        let mut race = Race::new(
            track.clone(),
            GridSize::new(1).unwrap(),
            Tuning::default(),
            sim::Items::PutAway,
        );
        let solids: Vec<_> = shapes::blocks(&track).map(|block| block.solid).collect();
        let is_inside = |eye: Vec3, solid: &Solid| {
            let from_centre = solid.turn.inverse() * (eye - solid.centre);
            (from_centre.abs() - solid.half).max_element() < 0.3
        };
        let settled = 1.0 - (-SWING / 60.0).exp();
        let clearance = Clearance::new(&track);
        let mut pulled = 0;
        let (mut slope, mut lowest, mut steepest) = (0.0, f32::MAX, 0.0_f32);
        while race.clock() < 45.0 {
            let inputs = bots::complete(&race, &[]);
            race.step(|kart| inputs[kart.index()]);
            let (_, kart) = race.karts().next().unwrap();
            let body = kart.body();
            let forward = body.facing();
            let wanted = super::slope(&track, kart, body.position, forward);
            slope += (wanted - slope) * settled;
            steepest = steepest.min(wanted);
            let middle = director::middle(body.position);
            let at = chase(body.position, forward, slope, |eye| {
                let share = clearance.share(middle, eye);
                pulled += u32::from(share < 1.0);
                share
            });
            let spot = kart.progress().spot();
            lowest = lowest.min(track.place(at.translation, spot).height);
            let hidden = solids.iter().any(|solid| is_inside(at.translation, solid));
            assert!(!hidden, "in a wall at {} m", spot.distance);
        }
        assert!(pulled < 60, "it came closer in {pulled} ticks");
        assert!(steepest < -0.45, "{steepest}");
        assert!(lowest > 1.2, "{lowest}");
    }

    /// Wherever it is on the road, and whichever way it faces.
    #[test]
    fn nothing_hides_a_kart_from_its_camera() {
        for source in [
            include_str!("../../../tracks/house.toml"),
            include_str!("../../../tracks/coaster.toml"),
        ] {
            let track = Track::parse(source).unwrap();
            let clearance = Clearance::new(&track);
            let space = sound::Space::new(shapes::solids(&track));
            let mut closest = f32::MAX;
            for road in track.samples().iter().step_by(4) {
                for (side, turn) in [-0.9, 0.0, 0.9]
                    .into_iter()
                    .flat_map(|side| (0..8).map(move |turn| (side, turn)))
                {
                    let position = road.across(side * road.half_width);
                    let turn = Quat::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_4);
                    let forward = turn * road.forward.with_y(0.0).normalize();
                    let climb = (-road.up().dot(forward)).atan2(road.up().y);
                    let middle = director::middle(position);
                    let eye = chase(position, forward, climb, |eye| clearance.share(middle, eye));
                    let eye = eye.translation;
                    assert!(space.is_clear(middle, eye), "{position} {forward}");
                    closest = closest.min(eye.distance(middle));
                }
            }
            assert!(closest < 4.0, "no wall was in the way: {closest}");
        }
    }

    #[test]
    fn the_camera_comes_closer_at_once_and_goes_back_little_by_little() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let mut camera = Chase::behind(
            GridSize::new(1).unwrap().karts().next().unwrap(),
            Race::new(
                Arc::new(track),
                GridSize::new(1).unwrap(),
                Tuning::default(),
                sim::Items::PutAway,
            )
            .karts()
            .next()
            .unwrap()
            .1
            .body(),
        );
        assert_eq!(camera.keep_in_sight(0.2, 0.1), 0.2);
        assert!((camera.keep_in_sight(1.0, 0.1) - 0.28).abs() < 1e-6);
        assert_eq!(camera.keep_in_sight(0.25, 0.1), 0.25, "never past the wall");
    }

    #[test]
    fn the_picture_does_not_turn_with_a_kart_that_tumbles() {
        let source = include_str!("../../../tracks/house.toml");
        let track = Arc::new(Track::parse(source).unwrap());
        let race = Race::new(
            track.clone(),
            GridSize::new(1).unwrap(),
            Tuning::default(),
            sim::Items::PutAway,
        );
        let (_, kart) = race.karts().next().unwrap();
        let (position, forward) = (kart.body().position, kart.body().facing());
        assert!(slope(&track, kart, position, forward).abs() < 0.05);
        let climbing = chase(position, forward, 0.5, |_| 1.0);
        let flat = chase(position, forward, 0.0, |_| 1.0);
        assert!(climbing.right().y.abs() < 1e-5, "it never rolls");
        assert!(climbing.forward().y > flat.forward().y + 0.3);
    }
}
