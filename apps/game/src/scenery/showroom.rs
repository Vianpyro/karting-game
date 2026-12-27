//! The kart that opens its nose behind the settings, and the toy engine that comes out of it.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::Duration;

use bevy::prelude::*;
use bevy::render::render_resource::Face;
use bevy::window::PrimaryWindow;

use super::{
    BRASS, GLOW, Model, Nose, RUBBER, carried, coated, join, kart, move_shadows, shown_if,
};
use crate::dress::Coat;
use crate::lobby::preview::Preview;
use crate::matter::Matter;
use crate::on_screen::{OnScreen, Seen};
use crate::paint::PLAYERS;
use crate::settings::Look;
use crate::sunlight::{Shadows, Toy, positions};
use crate::views::Arrange;

/// Where the bonnet turns, in the kart.
const HINGE: Vec3 = Vec3::new(0.0, 0.43, -0.86);
/// The bottom of the nose.
const NOSE: Vec3 = Vec3::new(0.0, 0.3, -1.1);
/// In seconds, as every time below.
const OPENS: f32 = 0.45;
const RISES: f32 = 0.7;
const RISE_BEGINS: f32 = 0.2;
const TURN: f32 = 5.0;
const PISTONS: usize = 3;
const SPECKS: usize = 12;
const BEAM: f32 = 1.3;

const CORAL: Color = Color::srgb(0.89, 0.27, 0.17);
const TEAL: Color = Color::srgb(0.13, 0.55, 0.52);
const BEECH: Color = Color::srgb(0.86, 0.66, 0.42);

/// Goes from 0 to 1, a little too far before the end.
fn back(share: f32) -> f32 {
    let left = share.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.4 * left.powi(3) + 1.4 * left.powi(2)
}

/// A part that moves, in the kart or in the engine.
#[derive(Clone, Copy, Component, Debug)]
pub(super) enum Piece {
    Bonnet,
    Light,
    Engine,
    Piston(usize),
    /// On the side of the engine where `z` has this sign.
    Flywheel(f32),
    Speck(usize),
}

/// How far the show has gone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Resource)]
struct Moment {
    /// Since the bonnet began to open.
    age: f32,
    /// Since then as well, for an engine that never went faster than it should.
    run: f32,
}

impl Moment {
    fn risen(self) -> f32 {
        ((self.age - RISE_BEGINS) / RISES).clamp(0.0, 1.0)
    }
}

impl Piece {
    /// Nothing while it is hidden in the nose.
    fn at(self, moment: Moment) -> Option<Transform> {
        let Moment { age, run } = moment;
        let up = moment.risen();
        match self {
            Self::Bonnet => {
                let open = 82_f32.to_radians() * back(age / OPENS);
                Some(Transform::from_translation(HINGE).with_rotation(Quat::from_rotation_x(open)))
            }
            Self::Light => {
                let size = (age / OPENS).min(1.0);
                (size > 0.0)
                    .then(|| Transform::from_translation(NOSE).with_scale(Vec3::splat(size)))
            }
            Self::Engine => (up > 0.0).then(|| {
                let floats = 0.03 * (2.0 * TAU * age / TURN).sin() * up;
                let above = Vec3::Y * (0.62 * back(up) + floats);
                let turned = TAU * run / TURN - 3.0 * (1.0 - up).powi(2) + 0.5;
                Transform::from_translation(NOSE + above)
                    .with_rotation(Quat::from_rotation_y(turned))
                    .with_scale(Vec3::splat(0.7 + 0.55 * back(up)))
            }),
            Self::Piston(rank) => {
                let part = rank as f32 / PISTONS as f32;
                let height = 0.17 + 0.05 * (TAU * (run + part)).sin();
                let across = 0.17 * (rank as f32 - 1.0);
                Some(Transform::from_xyz(across, height, 0.0))
            }
            Self::Flywheel(side) => {
                let turned = Quat::from_rotation_z(TAU * run / 4.0 + 0.4);
                Some(Transform::from_xyz(0.0, 0.03, 0.17 * side).with_rotation(turned))
            }
            Self::Speck(rank) => {
                let rank = rank as f32;
                let life = (2.0 * age / TURN + 0.381 * rank).fract();
                let angle = 2.4 * rank + 1.5 * life;
                let away = 0.2 + 0.28 * life;
                let place = Vec3::new(away * angle.cos(), 0.1 + life, away * angle.sin());
                let size = up * (0.5 * TAU * life).sin();
                (size > 0.0).then(|| {
                    Transform::from_translation(NOSE + place).with_scale(Vec3::splat(size))
                })
            }
        }
    }
}

/// Moves the engine when the mouse does.
#[derive(Debug, Default)]
struct Throttle {
    run: f32,
    /// Over the usual speed, in times that speed.
    haste: f32,
    /// In heights of the window.
    mouse: Option<Vec2>,
}

impl Throttle {
    fn turn(&mut self, mouse: Option<Vec2>, lasted: f32) {
        const MOST: f32 = 7.0;
        /// Of the mouse, in heights of the window per second.
        const FASTEST: f32 = 3.0;
        const RISES: f32 = 0.04;
        const SETTLES: f32 = 0.23;
        if lasted <= 0.0 {
            return;
        }
        let moved = self.mouse.zip(mouse).map_or(0.0, |(a, b)| a.distance(b));
        self.mouse = mouse;
        let wanted = MOST * (moved / lasted / FASTEST).min(1.0);
        let slowness = if wanted > self.haste { RISES } else { SETTLES };
        self.haste += (wanted - self.haste) * (1.0 - (-lasted / slowness).exp());
        self.run += (1.0 + self.haste) * lasted;
    }
}

/// The shapes, worked out beside the game.
pub(super) struct Showpiece {
    body: Mesh,
    bonnet: Mesh,
    light: Mesh,
    block: Mesh,
    piston: Mesh,
    flywheel: Mesh,
    speck: Mesh,
}

impl Showpiece {
    pub(super) fn new(look: Look) -> Self {
        let paint = PLAYERS[0];
        let flat = Quat::from_rotation_x(FRAC_PI_2);
        let part = |shape: Mesh, coat: Coat, at: Vec3| coated(shape, coat).translated_by(at);
        // The engine floats far enough from the ground to be fully lit.
        let shone = |shape| carried(shape, 0, 1.0);
        let bonnet = part(
            Cuboid::new(0.7, 0.05, 0.5).into(),
            (paint, Matter::Lacquer),
            Vec3::new(0.0, -0.035, -0.24),
        );
        let piston = join([
            part(
                Cylinder::new(0.045, 0.2).into(),
                (BRASS, Matter::Metal),
                Vec3::ZERO,
            ),
            part(
                Cylinder::new(0.07, 0.05).into(),
                (CORAL, Matter::Lacquer),
                Vec3::Y * 0.12,
            ),
        ]);
        let holes = (0..4).map(|n| {
            let hole = Mesh::from(Cylinder::new(0.024, 0.05)).rotated_by(flat);
            let at = 0.055 * Vec2::from_angle(FRAC_PI_2 * n as f32);
            part(hole, (RUBBER, Matter::Plastic), at.extend(0.0))
        });
        let button = Mesh::from(Cylinder::new(0.13, 0.04)).rotated_by(flat);
        let button = part(button, (TEAL, Matter::Plastic), Vec3::ZERO);
        let block = Cuboid::new(0.5, 0.22, 0.28).into();
        let speck = Sphere::new(0.028).mesh().uv(8, 6);
        Self {
            body: kart(paint, 0, look, Nose::Open),
            bonnet: carried(bonnet, 0, HINGE.y),
            light: light(),
            block: shone(part(block, (BEECH, Matter::Wood), Vec3::ZERO)),
            piston: shone(piston),
            flywheel: shone(join([button].into_iter().chain(holes))),
            speck: coated(speck, (GLOW, Matter::Bulb)),
        }
    }

    /// Below `set`, hidden with it.
    pub(super) fn raise(
        self,
        commands: &mut Commands,
        set: Entity,
        toy: &MeshMaterial3d<Toy>,
        glow: Handle<StandardMaterial>,
        mut keep: impl FnMut(Mesh) -> Handle<Mesh>,
    ) {
        let mut shape = |mesh| (Mesh3d(keep(mesh)), toy.clone());
        let (body, bonnet) = (shape(self.body), shape(self.bonnet));
        let (block, piston) = (shape(self.block), shape(self.piston));
        let (flywheel, speck) = (shape(self.flywheel), shape(self.speck));
        let light = (Mesh3d(keep(self.light)), MeshMaterial3d(glow));
        commands
            .spawn((ChildOf(set), Showcase, body))
            .with_children(|kart| {
                kart.spawn((Piece::Bonnet, bonnet));
                kart.spawn((Piece::Light, light));
                kart.spawn((Piece::Engine, block)).with_children(|engine| {
                    for rank in 0..PISTONS {
                        engine.spawn((Piece::Piston(rank), piston.clone()));
                    }
                    for side in [-1.0, 1.0] {
                        engine.spawn((Piece::Flywheel(side), flywheel.clone()));
                    }
                });
                for rank in 0..SPECKS {
                    kart.spawn((Piece::Speck(rank), speck.clone()));
                }
            });
    }
}

/// Cones inside each other, that fade on their way up.
fn light() -> Mesh {
    const CONES: usize = 7;
    join((1..=CONES).map(|n| {
        let part = n as f32 / CONES as f32;
        let cone = Mesh::from(ConicalFrustum {
            radius_top: 0.72 * part,
            radius_bottom: 0.26 * part,
            height: BEAM,
        });
        let cone = cone.translated_by(Vec3::Y * 0.5 * BEAM);
        let fades = |[_, y, _]: &[f32; 3]| [1.0, 0.8, 0.4, 0.085 * (1.0 - y / BEAM).max(0.0)];
        let colors: Vec<_> = positions(&cone).iter().map(fades).collect();
        cone.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    }))
}

/// Only the far side of a cone is drawn, so that the engine hides it and keeps its colours.
pub(super) fn glow() -> StandardMaterial {
    StandardMaterial {
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: Some(Face::Front),
        ..default()
    }
}

/// The kart itself.
#[derive(Component)]
struct Showcase;

/// A camera in front of the kart.
#[derive(Component)]
pub(crate) struct Visitor;

/// In the kart, whatever the shape of the picture.
fn eye(moment: Moment) -> Transform {
    const CLOSER: f32 = 1.35;
    /// The title of the tile is on the other side.
    const ASIDE: Vec3 = Vec3::new(0.3, 0.0, 0.16);
    let near = moment.risen();
    let near = near * near * (3.0 - 2.0 * near);
    let target = ASIDE + Vec3::new(0.0, 0.85, -0.75).lerp(Vec3::new(0.0, 0.95, -0.95), near);
    let away = Vec3::new(1.9, 0.8, -3.5) / 1.0.lerp(CLOSER, near);
    Transform::from_translation(target + away).looking_at(target, Vec3::Y)
}

/// Up and down, wide enough for the whole kart in a narrow picture.
fn field(ratio: f32) -> f32 {
    const NARROW: f32 = 1.2;
    let half = 17_f32.to_radians().tan();
    2.0 * (half * (NARROW / ratio).max(1.0)).atan()
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Moment>().add_systems(
        Update,
        (
            reveal,
            (advance, move_pieces, visit).chain().run_if(is_open),
        )
            .chain()
            .after(move_shadows)
            .in_set(Arrange)
            .run_if(resource_exists::<Shadows>),
    );
}

fn is_open(on_screen: OnScreen) -> bool {
    matches!(on_screen.seen(), Some(Seen::Showroom(_)))
}

/// Puts the kart in the place of the first one of the race.
fn reveal(
    on_screen: OnScreen,
    models: Query<(&Model, &Transform)>,
    mut showcases: Query<(&Showcase, &mut Transform, &mut Visibility), Without<Model>>,
) {
    let Some(seen) = on_screen.seen() else { return };
    let first = models.iter().find(|(model, _)| model.0 == 0);
    let place = first.filter(|_| matches!(seen, Seen::Showroom(_)));
    for (_, mut at, mut shown) in &mut showcases {
        shown.set_if_neq(shown_if(place.is_some()));
        if let Some((_, place)) = place {
            at.set_if_neq(*place);
        }
    }
}

fn advance(
    (preview, time): (Option<Res<Preview>>, Res<Time<Real>>),
    window: Query<&Window, With<PrimaryWindow>>,
    mut throttle: Local<Throttle>,
    mut moment: ResMut<Moment>,
) {
    let age = preview.map_or(Duration::ZERO, |preview| preview.age(time.elapsed()));
    if age.is_zero() {
        *throttle = Throttle::default();
    } else {
        let mouse = window.iter().next().and_then(|window| {
            let at = window.cursor_position()?;
            Some(at / window.height().max(1.0))
        });
        throttle.turn(mouse, time.delta_secs());
    }
    *moment = Moment {
        age: age.as_secs_f32(),
        run: throttle.run,
    };
}

fn move_pieces(moment: Res<Moment>, mut pieces: Query<(&Piece, &mut Transform, &mut Visibility)>) {
    for (piece, mut at, mut shown) in &mut pieces {
        let found = piece.at(*moment);
        shown.set_if_neq(shown_if(found.is_some()));
        if let Some(found) = found {
            at.set_if_neq(found);
        }
    }
}

fn visit(
    moment: Res<Moment>,
    models: Query<(&Model, &Transform)>,
    mut visitors: Query<(&Visitor, &mut Transform, &mut Projection), Without<Model>>,
) {
    let Some((_, kart)) = models.iter().find(|(model, _)| model.0 == 0) else {
        return;
    };
    for (_, mut at, mut projection) in &mut visitors {
        at.set_if_neq(*kart * eye(*moment));
        if let Projection::Perspective(lens) = &mut *projection {
            lens.fov = field(lens.aspect_ratio);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::camera::CameraProjection;

    use super::*;

    const CLOSED: Moment = Moment { age: 0.0, run: 0.0 };

    fn all() -> impl Iterator<Item = Piece> {
        [Piece::Bonnet, Piece::Light, Piece::Engine]
            .into_iter()
            .chain((0..PISTONS).map(Piece::Piston))
            .chain([-1.0, 1.0].map(Piece::Flywheel))
            .chain((0..SPECKS).map(Piece::Speck))
    }

    fn open(moment: Moment) -> f32 {
        let bonnet = Piece::Bonnet.at(moment).unwrap_or_default();
        bonnet.rotation.to_scaled_axis().x.to_degrees()
    }

    fn height(age: f32) -> Option<f32> {
        let moment = Moment { age, run: age };
        Some(Piece::Engine.at(moment)?.translation.y)
    }

    #[test]
    fn nothing_comes_out_of_a_closed_nose() {
        assert!(open(CLOSED).abs() < 1e-3);
        for piece in [Piece::Light, Piece::Engine] {
            assert_eq!(piece.at(CLOSED), None, "{piece:?}");
        }
        assert!((0..SPECKS).all(|rank| Piece::Speck(rank).at(CLOSED).is_none()));
    }

    #[test]
    fn the_bonnet_then_the_engine_go_too_far_and_settle() {
        let at = |age| open(Moment { age, run: 0.0 });
        assert!(at(0.05) > 5.0 && at(0.05) < 45.0);
        assert!(at(0.3) > 85.0, "{}", at(0.3));
        assert!((at(0.45) - 82.0).abs() < 1e-2 && at(9.0) == at(0.45));
        assert_eq!(height(0.2), None);
        let settled = NOSE.y + 0.62;
        assert!(height(0.7).is_some_and(|y| y > settled + 0.05));
        for age in [0.9, 3.0, 60.0] {
            assert!(height(age).is_some_and(|y| (y - settled).abs() < 0.031));
        }
    }

    #[test]
    fn everything_moves_without_a_jump() {
        const STEP: f32 = 1e-3;
        for piece in all() {
            let mut before = piece.at(CLOSED);
            for n in 1..7000 {
                let age = n as f32 * STEP;
                let now = piece.at(Moment { age, run: age });
                if let (Some(a), Some(b)) = (before, now) {
                    // A speck is too small to be seen when it comes back down.
                    let is_seen = a.scale.x.max(b.scale.x) > 0.05;
                    let moved = a.translation.distance(b.translation);
                    let turned = a.rotation.angle_between(b.rotation);
                    assert!(!is_seen || moved < 0.02, "{piece:?} at {age}: {moved}");
                    assert!(turned < 0.02, "{piece:?} at {age}: {turned}");
                }
                before = now;
            }
        }
    }

    #[test]
    fn a_quick_mouse_drives_the_engine_eight_times_faster() {
        const FRAME: f32 = 1.0 / 60.0;
        let mut throttle = Throttle::default();
        let mut at = Vec2::ZERO;
        let mut pass = |throttle: &mut Throttle, speed: f32, time: f32| {
            let before = throttle.run;
            let frames = (time / FRAME).round();
            for _ in 0..frames as usize {
                at.x += speed * FRAME;
                throttle.turn(Some(at), FRAME);
            }
            (throttle.run - before) / (frames * FRAME)
        };
        assert!((pass(&mut throttle, 0.0, 1.0) - 1.0).abs() < 1e-3);
        pass(&mut throttle, 3.0, 0.12);
        assert!(throttle.haste > 0.9 * 7.0, "{}", throttle.haste);
        assert!((pass(&mut throttle, 90.0, 1.0) - 8.0).abs() < 0.1);
        pass(&mut throttle, 0.0, 0.2);
        assert!(throttle.haste > 1.0, "it stops at once");
        pass(&mut throttle, 0.0, 0.5);
        assert!(throttle.haste < 0.5, "{}", throttle.haste);
        pass(&mut throttle, 1.5, 1.0);
        assert!((throttle.haste - 3.5).abs() < 0.1);

        let before = throttle.haste;
        throttle.turn(None, FRAME);
        throttle.turn(Some(Vec2::splat(9.0)), FRAME);
        assert!(throttle.haste < before, "a mouse that comes back jumps");
    }

    #[test]
    fn the_camera_comes_closer_and_keeps_the_kart_in_sight() {
        let far = |moment| eye(moment).translation.distance(NOSE);
        let open = Moment { age: 2.0, run: 2.0 };
        assert!(far(open) < 0.85 * far(CLOSED));
        for (moment, ratio) in [(CLOSED, 0.6), (CLOSED, 1.0), (CLOSED, 2.4), (open, 0.8)] {
            let from_kart = eye(moment).to_matrix().inverse();
            let lens = PerspectiveProjection {
                fov: field(ratio),
                aspect_ratio: ratio,
                ..default()
            };
            let lens = lens.get_clip_from_view();
            // The bonnet and the lamps.
            for at in [
                Vec3::new(-0.35, 0.43, -1.35),
                Vec3::new(0.35, 0.3, -1.35),
                NOSE,
            ] {
                let seen = (lens * from_kart).project_point3(at);
                assert!(
                    seen.xy().abs().max_element() < 1.0,
                    "{ratio}: {at} at {seen}"
                );
            }
        }
    }
}
