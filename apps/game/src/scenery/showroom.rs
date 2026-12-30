//! The kart that opens its nose behind the settings, and the toy engine that comes out of it.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::Duration;

use bevy::prelude::*;
use bevy::render::render_resource::Face;
use bevy::window::PrimaryWindow;
use sim::{Entrant, Vehicle};

use super::toys::{Toy, kart_of};
use super::{GLOW, Model, RUBBER, carried, coated, join, move_shadows, shown_if};
use crate::dress::{BRASS, Coat};
use crate::lobby::preview::Preview;
use crate::matter::Matter;
use crate::on_screen::{OnScreen, Seen};
use crate::settings::Look;
use crate::sunlight::{self, Shadows, positions};
use crate::views::Arrange;

/// The bottom of the nose.
const NOSE: Vec3 = Vec3::new(0.0, 0.335, -1.0);

/// The one that opens its nose.
const OPENED: Vehicle = Vehicle::Clockwork;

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
                let hinge = kart_of(OPENED).bonnet.at;
                let open = 82_f32.to_radians() * back(age / OPENS);
                Some(Transform::from_translation(hinge).with_rotation(Quat::from_rotation_x(open)))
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
                Some(Transform::from_xyz(0.0, 0.03, side * 0.17).with_rotation(turned))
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
        let entrant = Entrant {
            vehicle: OPENED,
            ..Entrant::of_place(0)
        };
        let kart = Toy::of(0, entrant, look);
        let flat = Quat::from_rotation_x(FRAC_PI_2);
        let part = |shape: Mesh, coat: Coat, at: Vec3| coated(shape, coat).translated_by(at);
        // The engine floats far enough from the ground to be fully lit.
        let shone = |shape| carried(shape, 0, 1.0);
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
            body: open(kart),
            bonnet: kart.bonnet(),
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
        toy: &MeshMaterial3d<sunlight::Toy>,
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

/// Without its bonnet, and with light at the bottom of the nose.
fn open(kart: Toy) -> Mesh {
    let glow = coated(Cuboid::new(0.44, 0.02, 0.56).into(), (GLOW, Matter::Bulb));
    join([kart.standing(), carried(glow.translated_by(NOSE), 0, 0.0)])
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
        let fades = |[_, y, _]: &[f32; 3]| [1.0, 0.8, 0.4, 0.085 * (1.0 - y / BEAM)];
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
    const CLOSER: f32 = 1.18;
    /// The title of the tile is on the other side.
    const ASIDE: Vec3 = Vec3::new(0.5, 0.0, 0.27);
    let near = moment.risen();
    let near = near * near * (3.0 - 2.0 * near);
    let target = ASIDE + Vec3::new(0.0, 1.02, -0.75).lerp(Vec3::new(0.0, 1.1, -0.9), near);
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

/// The race at rest begins with the same vehicle.
fn is_opened(model: &Model) -> bool {
    model.place == 0 && model.vehicle == OPENED
}

/// Puts the kart in the place of the first one of the race.
fn reveal(
    on_screen: OnScreen,
    models: Query<(&Model, &Transform)>,
    mut showcases: Query<(&Showcase, &mut Transform, &mut Visibility), Without<Model>>,
) {
    let Some(seen) = on_screen.seen() else { return };
    let first = models.iter().find(|(model, _)| is_opened(model));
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
    let Some((_, kart)) = models.iter().find(|(model, _)| is_opened(model)) else {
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
pub(crate) fn poses(world: &mut World) -> Vec<GlobalTransform> {
    let mut pieces = world.query_filtered::<&GlobalTransform, With<Piece>>();
    pieces.iter(world).copied().collect()
}

#[cfg(test)]
mod tests {
    use bevy::camera::CameraProjection;
    use bevy::math::DVec2;
    use bevy::mesh::VertexAttributeValues;
    use bevy::window::WindowResolution;

    use super::*;
    use crate::lobby::Tile;
    use crate::lobby::preview::Pane;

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

    /// Where a part is once the engine is out, at this turn of the engine.
    fn settled(piece: Piece, run: f32) -> Transform {
        piece.at(Moment { age: 9.0, run }).unwrap()
    }

    /// Between the angles of two parts, which only turn around one axis.
    fn turned(from: Transform, to: Transform) -> Vec3 {
        (to.rotation * from.rotation.inverse()).to_scaled_axis()
    }

    fn check(found: Vec3, wanted: Vec3, what: &str) {
        assert!(found.abs_diff_eq(wanted, 1e-3), "{what}: {found}");
    }

    #[test]
    fn the_nose_is_at_the_front_of_the_kart() {
        let [bonnet, light] = [Piece::Bonnet, Piece::Light].map(|piece| settled(piece, 0.0));
        assert!(bonnet.translation.z < 0.0);
        assert!(light.translation.z < bonnet.translation.z);
    }

    #[test]
    fn the_light_grows_while_the_bonnet_opens() {
        let size = |share| {
            let moment = Moment {
                age: share * OPENS,
                run: 0.0,
            };
            Piece::Light.at(moment).unwrap().scale
        };
        check(size(0.5), Vec3::splat(0.5), "half open");
        assert_eq!([1.0, 9.0].map(size), [Vec3::ONE; 2]);
    }

    #[test]
    fn the_engine_grows_turns_and_floats() {
        let engine = |age| Piece::Engine.at(Moment { age, run: 0.0 }).unwrap();
        // Half way, it is already a little too large.
        let half = engine(RISE_BEGINS + 0.5 * RISES);
        check(
            half.translation - NOSE,
            Vec3::Y * 0.6657,
            "its height half way",
        );
        check(half.scale, Vec3::splat(1.2775), "its size half way");
        check(
            half.rotation.to_scaled_axis(),
            Vec3::Y * -0.25,
            "its turn half way",
        );
        for (age, floats) in [(2.5, 0.0), (3.125, 0.03), (3.75, 0.0), (4.375, -0.03)] {
            let out = engine(age);
            check(
                out.translation - NOSE,
                Vec3::Y * (0.62 + floats),
                "its height",
            );
            check(out.scale, Vec3::splat(1.25), "its size");
            check(out.rotation.to_scaled_axis(), Vec3::Y * 0.5, "its turn");
        }
        let [from, to] = [0.0, 0.25 * TURN].map(|run| settled(Piece::Engine, run));
        check(turned(from, to), Vec3::Y * FRAC_PI_2, "a quarter of a turn");
    }

    #[test]
    fn pistons_follow_each_other_by_a_third_of_a_turn() {
        for (rank, across, first) in [(0, -0.17, 0.0), (1, 0.0, 2.0 / 3.0), (2, 0.17, 1.0 / 3.0)] {
            for (part, height) in [(0.0, 0.17), (0.25, 0.22), (0.75, 0.12), (1.25, 0.22)] {
                let at = settled(Piece::Piston(rank), first + part).translation;
                check(at, Vec3::new(across, height, 0.0), "a piston");
            }
        }
    }

    #[test]
    fn a_flywheel_turns_on_each_side() {
        for side in [-1.0, 1.0] {
            let at = |run| settled(Piece::Flywheel(side), run);
            check(
                at(0.0).translation,
                Vec3::new(0.0, 0.03, 0.17 * side),
                "a flywheel",
            );
            check(
                at(0.0).rotation.to_scaled_axis(),
                Vec3::Z * 0.4,
                "its first turn",
            );
            check(
                turned(at(0.0), at(1.0)),
                Vec3::Z * FRAC_PI_2,
                "a quarter of a turn",
            );
        }
    }

    #[test]
    fn specks_go_up_around_the_engine_and_fade() {
        for (rank, age, place, size) in [
            (0, 1.25, Vec3::new(0.2488, 0.6000, 0.2318), 1.0000),
            (1, 1.25, Vec3::new(-0.3737, 0.9810, -0.2448), 0.3652),
            (0, 0.55, Vec3::new(0.2475, 0.3200, 0.0848), 0.3187),
            (4, 3.0, Vec3::new(-0.1227, 0.8240, -0.3836), 0.7624),
        ] {
            let speck = Piece::Speck(rank).at(Moment { age, run: 0.0 }).unwrap();
            check(speck.translation - NOSE, place, "a speck");
            check(speck.scale, Vec3::splat(size), "its size");
        }
    }

    #[test]
    fn the_engine_is_built_whole() {
        let mut world = World::new();
        let set = world.spawn_empty().id();
        let (toy, glow) = (MeshMaterial3d::default(), Handle::default());
        let piece = Showpiece::new(Look::Night);
        piece.raise(&mut world.commands(), set, &toy, glow, |_| {
            Handle::default()
        });
        world.flush();
        let mut pieces = world.query::<&Piece>();
        let mut found: Vec<_> = pieces
            .iter(&world)
            .map(|piece| format!("{piece:?}"))
            .collect();
        let mut wanted: Vec<_> = all().map(|piece| format!("{piece:?}")).collect();
        found.sort();
        wanted.sort();
        assert_eq!(found, wanted);
    }

    #[test]
    fn the_light_widens_and_fades_on_its_way_up() {
        let mesh = light();
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("it has no colour");
        };
        let mut widest = [0.0_f32; 2];
        let mut narrowest = [f32::INFINITY; 2];
        for (at, color) in positions(&mesh).iter().zip(colors) {
            let at = Vec3::from(*at);
            let is_up = at.y > 0.5 * BEAM;
            let (end, glows) = if is_up { (BEAM, 0.0) } else { (0.0, 0.085) };
            assert!((at.y - end).abs() < 1e-3, "{at}");
            assert!((color[3] - glows).abs() < 1e-3, "{at}: {color:?}");
            let away = at.xz().length();
            let end = usize::from(is_up);
            widest[end] = widest[end].max(away);
            if away > 1e-3 {
                narrowest[end] = narrowest[end].min(away);
            }
        }
        for (found, wanted) in [
            (widest, [0.26, 0.72]),
            (narrowest, [0.26 / 7.0, 0.72 / 7.0]),
        ] {
            let away = Vec2::from(found).distance(Vec2::from(wanted));
            assert!(away < 1e-3, "{found:?}, not {wanted:?}");
        }
        let glow = glow();
        assert!(glow.unlit && glow.alpha_mode == AlphaMode::Add);
        assert_eq!(glow.cull_mode, Some(Face::Front));
    }

    #[test]
    fn the_camera_starts_and_stops_slowly() {
        let at = |share: f32| {
            let age = RISE_BEGINS + share * RISES;
            eye(Moment { age, run: age }).translation
        };
        let way = at(0.0).distance(at(1.0));
        assert!(at(0.5).distance(at(0.0).midpoint(at(1.0))) < 0.1 * way);
        assert!(at(0.05).distance(at(0.0)) < 0.02 * way);
        assert!(at(0.95).distance(at(1.0)) < 0.02 * way);
        for share in [0.0, 1.0] {
            let from = at(share);
            assert!(from.z < NOSE.z && from.y > NOSE.y, "{from}");
        }
    }

    #[test]
    fn a_narrow_picture_shows_as_much_from_side_to_side() {
        for ratio in [1.2, 1.6, 2.4] {
            assert!((field(ratio).to_degrees() - 34.0).abs() < 1e-3);
        }
        let across = |ratio: f32| (0.5 * field(ratio)).tan() * ratio;
        assert!((across(0.6) - across(1.2)).abs() < 1e-5);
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
    fn the_mouse_is_as_quick_in_a_window_of_any_size() {
        const FRAME: Duration = Duration::from_millis(100);
        let run = |height: u32| {
            let mut world = World::new();
            world.init_resource::<Moment>();
            world.insert_resource(Time::new_with(Real::default()));
            world.insert_resource(Preview::Playing {
                pane: Pane::Tile(Tile::Settings),
                since: Duration::ZERO,
            });
            let resolution = WindowResolution::new(2 * height, height);
            let window = Window {
                resolution,
                ..default()
            };
            let window = world.spawn((window, PrimaryWindow)).id();
            let advance = world.register_system(advance);
            for share in [0.2, 0.35] {
                let at = DVec2::splat(share * f64::from(height));
                let mut window = world.get_mut::<Window>(window).unwrap();
                window.set_physical_cursor_position(Some(at));
                world.resource_mut::<Time<Real>>().advance_by(FRAME);
                world.run_system(advance).unwrap();
            }
            world.resource::<Moment>().run
        };
        // It crosses 0.15 of the height each way in 0.1 s, slower than what counts as the fastest.
        let haste = 7.0 * 0.15 * 2_f32.sqrt() / 0.1 / 3.0 * (1.0 - (-0.1_f32 / 0.04).exp());
        for height in [360, 720, 1440] {
            let run = run(height);
            assert!((run - 0.2 - 0.1 * haste).abs() < 1e-3, "{height}: {run}");
        }
    }

    #[test]
    fn the_camera_comes_closer_and_keeps_the_kart_in_sight() {
        let far = |moment| eye(moment).translation.distance(NOSE);
        let open = Moment { age: 2.0, run: 2.0 };
        assert!(far(open) < 0.9 * far(CLOSED));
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
