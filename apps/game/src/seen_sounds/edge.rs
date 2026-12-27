//! Points to the karts that are heard outside of the picture, from the edge of each view.

use std::f32::consts::PI;

use bevy::prelude::*;
use track::GRID_PLACES;

use super::paint::{Shape, Stickers, color};
use super::{Cloud, Eye, Eyes, Noise, Source};
use crate::Screen;
use crate::race::{Driving, Show};
use crate::settings::Settings;
use crate::views::{self, View};

/// From the edge of the view to the middle of a marker, in hundredths of its height.
const INSET: f32 = 5.0;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        OnEnter(Screen::Race),
        spawn
            .in_set(Show)
            .after(views::spawn)
            .run_if(resource_exists::<Stickers>),
    )
    .add_systems(
        Update,
        point
            .after(views::Arrange)
            .run_if(resource_exists::<Driving>),
    );
}

/// Points to a kart from a view.
#[derive(Component)]
struct Marker {
    rank: usize,
    kart: usize,
}

fn spawn(
    mut commands: Commands,
    stickers: Res<Stickers>,
    views: Query<(Entity, &View), Added<View>>,
) {
    let inset = vh(INSET);
    for (camera, view) in &views {
        let marker = |kart| {
            (
                Marker {
                    rank: view.rank,
                    kart,
                },
                ImageNode::new(stickers.0.clone()),
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    ..default()
                },
            )
        };
        commands
            .spawn((
                DespawnOnExit(Screen::Race),
                UiTargetCamera(camera),
                Node {
                    position_type: PositionType::Absolute,
                    left: inset,
                    right: inset,
                    top: inset,
                    bottom: inset,
                    ..default()
                },
            ))
            .with_children(|edge| (0..GRID_PLACES).for_each(|kart| _ = edge.spawn(marker(kart))));
    }
}

/// How far to the right of the middle of the picture a point is, up to half a turn.
fn aside(eye: &Eye, point: Vec3) -> f32 {
    let from = point - eye.at;
    from.dot(eye.right).atan2(from.dot(eye.ahead))
}

/// From the top left of the edge, 0, to the bottom right, 1. What is beside the picture is on a
/// side, and goes down then to the middle as it comes behind.
fn place(aside: f32, half_field: f32, aspect: f32) -> Vec2 {
    let behind = ((aside.abs() - half_field) / (PI - half_field)).clamp(0.0, 1.0);
    // In heights of the picture.
    let along = behind * (0.5 + 0.5 * aspect);
    let (right, down) = if along < 0.5 {
        (1.0, 0.5 + along)
    } else {
        (1.0 - (along - 0.5) / aspect, 1.0)
    };
    Vec2::new(if aside < 0.0 { 1.0 - right } else { right }, down)
}

/// In hundredths of the height of the view. A closer kart has a larger one.
fn size(noise: Noise, away: f32) -> f32 {
    let loudness = noise.loudness();
    let near = (1.0 - away / loudness.heard).clamp(0.0, 1.0);
    32.0 * loudness.size * (0.5 + 0.5 * near)
}

fn point(
    cloud: Option<Res<Cloud>>,
    driving: Res<Driving>,
    settings: Res<Settings>,
    eyes: Eyes,
    mut markers: Query<(&Marker, &mut Node, &mut ImageNode)>,
) {
    let eyes = match cloud {
        Some(_) => eyes.of(driving.race()),
        None => Vec::new(),
    };
    for (marker, mut node, mut image) in &mut markers {
        let shown = cloud.as_ref().and_then(|cloud| {
            let eye = eyes.iter().find(|eye| eye.rank == marker.rank)?;
            let source = cloud.sources[marker.kart]?;
            let is_told = eye.kart.index() != marker.kart
                && eye.hears(source.noise, source.at)
                && !eye.frames(source.at);
            is_told.then_some((eye, source))
        });
        let Some((eye, Source { noise, at })) = shown else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        let place = place(aside(eye, at), eye.half.x.atan(), eye.half.x / eye.half.y);
        let size = vh(size(noise, eye.ear.distance(at)));
        node.display = Display::Flex;
        (node.width, node.height) = (size, size);
        (node.left, node.top) = (percent(100.0 * place.x), percent(100.0 * place.y));
        node.margin = UiRect {
            left: size * -0.5,
            top: size * -0.5,
            ..default()
        };
        image.color = color(noise);
        image.rect = Some(Shape::of(noise, settings.sound_shapes).rect());
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    #[test]
    fn a_marker_goes_down_a_side_and_under_the_view_as_its_kart_comes_behind() {
        let at = |aside| place(aside, 0.5, 2.0);
        assert_eq!(at(0.5), Vec2::new(1.0, 0.5));
        assert_eq!(at(0.2), Vec2::new(1.0, 0.5), "above the picture");
        assert_eq!(at(PI), Vec2::new(0.5, 1.0));
        // A third of the way is the corner, on a view twice as wide as it is high.
        let corner = at(0.5 + (PI - 0.5) / 3.0);
        assert!(corner.distance(Vec2::ONE) < 1e-5, "{corner}");
        let side = at(0.5 + (PI - 0.5) / 6.0);
        assert!(side.distance(Vec2::new(1.0, 0.75)) < 1e-5, "{side}");
        let below = at(0.5 + (PI - 0.5) * 2.0 / 3.0);
        assert!(below.distance(Vec2::new(0.75, 1.0)) < 1e-5, "{below}");
        for aside in [0.5, 1.0, FRAC_PI_2, 2.0, 3.0] {
            let (right, left) = (at(aside), at(-aside));
            assert!((left.x - (1.0 - right.x)).abs() < 1e-6 && left.y == right.y);
        }
    }

    #[test]
    fn a_closer_and_louder_kart_has_a_larger_marker() {
        assert!((size(Noise::Boost, 0.0) - 7.68).abs() < 1e-4);
        assert!((size(Noise::Boost, 60.0) - 3.84).abs() < 1e-4);
        assert!((size(Noise::Boost, 30.0) - 5.76).abs() < 1e-4);
        assert!(size(Noise::Engine, 5.0) < size(Noise::Drift, 5.0));
    }
}
