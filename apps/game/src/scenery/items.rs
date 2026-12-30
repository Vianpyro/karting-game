//! The presents that wait on the road, the bricks that karts leave there and the bubbles around
//! them.

use bevy::mesh::MeshTag;
use bevy::prelude::*;
use sim::{BRICK, BUBBLE, TICKS_PER_SECOND};
use track::{GRID_PLACES, Track};

use super::effects::scatter;
use super::{Dress, coated, join, shown_if};
use crate::matter::Matter;
use crate::on_screen::OnScreen;
use crate::paint::PLAYERS;
use crate::particles::{self, Paint, Particles, Traits};

/// Half of the side of a present, in metres.
const PRESENT: f32 = 0.42;
/// Between the road and its middle.
const HOVER: f32 = 0.75;
/// Seconds that it takes to come back.
const GROWS: f32 = 0.35;
/// Of a bubble, in metres.
const RADIUS: f32 = 1.6;
/// From the ground to the middle of what it surrounds.
const MIDDLE: f32 = 0.7;

/// One of the boxes of the track, in their order.
#[derive(Clone, Copy, Component, Debug)]
pub(crate) struct Present(usize);

/// The brick of the kart in this place of the grid.
#[derive(Clone, Copy, Component, Debug)]
pub(crate) struct Block(usize);

/// The bubble of the kart in this place of the grid.
#[derive(Clone, Copy, Component, Debug)]
pub(crate) struct Bubble(usize);

pub(super) struct Shapes {
    presents: Vec<Mesh>,
    boxes: usize,
    bricks: [Mesh; GRID_PLACES],
}

impl Shapes {
    pub(super) fn new(track: &Track, dress: &Dress) -> Self {
        let papers = [(0, 3), (4, 6), (2, 0)];
        let presents =
            papers.map(|(paper, ribbon)| present(dress.paints[paper], dress.paints[ribbon]));
        Self {
            presents: presents.into(),
            boxes: track.item_boxes().len(),
            bricks: PLAYERS.map(brick),
        }
    }

    pub(super) fn presents(
        &mut self,
        keep: &mut impl FnMut(Mesh) -> Handle<Mesh>,
    ) -> Vec<(Present, Mesh3d, Visibility)> {
        let shapes: Vec<_> = self.presents.drain(..).map(keep).collect();
        let hung = shapes.iter().cycle().take(self.boxes).enumerate();
        hung.map(|(n, shape)| (Present(n), Mesh3d(shape.clone()), Visibility::Hidden))
            .collect()
    }

    pub(super) fn bricks(
        self,
        keep: &mut impl FnMut(Mesh) -> Handle<Mesh>,
    ) -> Vec<(Block, Mesh3d, Visibility)> {
        let shapes = self.bricks.into_iter().map(keep).enumerate();
        shapes
            .map(|(place, shape)| (Block(place), Mesh3d(shape), Visibility::Hidden))
            .collect()
    }
}

pub(super) fn bubbles(
    square: &Handle<Mesh>,
    paint: &Handle<Particles>,
) -> impl Iterator<Item = impl Bundle> {
    (0..GRID_PLACES).map(|place| {
        let drawn = particles::drawn(square.clone(), paint.clone());
        (Bubble(place), drawn, Visibility::Hidden)
    })
}

fn present(paper: Color, ribbon: Color) -> Mesh {
    let band = PRESENT * 0.28;
    let around = 2.0 * PRESENT + 0.03;
    let ribbon = (ribbon, Matter::Lacquer);
    let bow = [-1.0, 1.0].map(|side| {
        let turned = Quat::from_rotation_z(side * 0.6);
        let ring = Mesh::from(Torus::new(0.05, 0.13)).rotated_by(Quat::from_rotation_x(1.57));
        let at = Vec3::new(side * 0.12, PRESENT + 0.09, 0.0);
        coated(ring.rotated_by(turned).translated_by(at), ribbon)
    });
    let bands = [
        Vec3::new(band, around, around),
        Vec3::new(around, around, band),
    ];
    join(
        [coated(
            Cuboid::from_length(2.0 * PRESENT).into(),
            (paper, Matter::Card),
        )]
        .into_iter()
        .chain(bands.map(|size| coated(Cuboid::from_size(size).into(), ribbon)))
        .chain(bow),
    )
}

/// With six studs, as long as it is wide for whoever arrives.
fn brick(color: Color) -> Mesh {
    let coat = (color, Matter::Plastic);
    let height = 2.0 * BRICK * 0.78;
    let body = Cuboid::new(1.5, height, 0.96);
    let studs = (0..6).map(|n| {
        let at = Vec3::new(
            0.48 * (n % 3 - 1) as f32,
            BRICK - 0.07,
            0.46 * ((n / 3) as f32 - 0.5),
        );
        let stud = Cylinder::new(0.15, 0.14).mesh().resolution(12).build();
        coated(stud.translated_by(at), coat)
    });
    let low = Vec3::Y * (height / 2.0 - BRICK);
    join(std::iter::once(coated(Mesh::from(body).translated_by(low), coat)).chain(studs))
}

type Others = (Without<Present>, Without<Block>);

pub(crate) fn play(
    on_screen: OnScreen,
    (time, fixed): (Res<Time>, Res<Time<Fixed>>),
    mut presents: Query<(&Present, &mut Transform, &mut Visibility)>,
    mut bricks: Query<(&Block, &mut Transform, &mut Visibility), Without<Present>>,
    mut bubbles: Query<(&Bubble, &mut Transform, &mut MeshTag, &mut Visibility), Others>,
) {
    let Some(seen) = on_screen.seen() else { return };
    let (race, late) = (seen.race(), 1.0 - fixed.overstep_fraction());
    let late = late / TICKS_PER_SECOND as f32;
    let now = race.clock() - late;

    let boxes: Vec<_> = race.boxes().zip(race.track().item_boxes()).collect();
    for (Present(n), mut at, mut shown) in &mut presents {
        let there = boxes.get(*n).filter(|(is_there, _)| *is_there);
        let size = there.map(|_| (at.scale.x + time.delta_secs() / GROWS).min(1.0));
        shown.set_if_neq(shown_if(size.is_some()));
        let phase = *n as f32 * 1.3;
        *at = match (size, there) {
            (Some(size), Some((_, place))) => {
                let up = HOVER + 0.08 * (2.4 * now + phase).sin();
                Transform::from_translation(*place + up * Vec3::Y)
                    .with_rotation(Quat::from_rotation_y(1.1 * now + phase))
                    .with_scale(Vec3::splat(size))
            }
            _ => Transform::from_scale(Vec3::ZERO),
        };
    }

    let karts = seen.between(fixed.overstep_fraction());
    for (Block(place), mut at, mut shown) in &mut bricks {
        let brick = karts.get(*place).and_then(|(_, kart, _)| kart.bag.brick);
        shown.set_if_neq(shown_if(brick.is_some()));
        let Some(brick) = brick else { continue };
        let left = brick.lands.seconds_since(race.tick()) + late;
        let road = race.track().at(brick.spot);
        let [turn, ..] = scatter(brick.lands.count());
        let lies = Transform::default()
            .looking_to(road.forward, road.up())
            .rotation
            * Quat::from_rotation_y(0.5 * turn);
        *at = Transform::from_translation(brick.position(race.track(), left))
            .with_rotation(lies * Quat::from_rotation_x(-7.0 * left.max(0.0)));
    }

    for (Bubble(place), mut at, mut tag, mut shown) in &mut bubbles {
        let kart = karts.get(*place);
        let kart = kart.filter(|(_, kart, _)| kart.has_bubble(race.tick()));
        shown.set_if_neq(shown_if(kart.is_some()));
        let Some((id, kart, body)) = kart else {
            continue;
        };
        let left = kart.bag.bubble_until.seconds_since(race.tick()) + late;
        let blown = ((BUBBLE - left) / 0.3).clamp(0.3, 1.0);
        let middle = body.position + body.orientation * (MIDDLE * Vec3::Y);
        *at = Transform::from_translation(middle).with_scale(Vec3::splat(RADIUS * blown));
        *tag = MeshTag::from(Traits {
            paint: Paint::Bubble(*id),
            age: 1.0 - left / BUBBLE,
            seed: (*place * 25) as u8,
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::scenery::dress;
    use crate::settings::Look;

    #[test]
    fn a_brick_is_as_high_as_the_race_knows_it() {
        let shape = brick(Color::WHITE);
        let heights = crate::sunlight::positions(&shape).iter().map(|at| at[1]);
        let (low, high) = heights.fold((0.0_f32, 0.0_f32), |(low, high), y| {
            (low.min(y), high.max(y))
        });
        assert!((low + BRICK).abs() < 1e-3 && (high - BRICK).abs() < 1e-3);
    }

    #[test]
    fn every_box_of_a_track_has_its_present() {
        let track = Track::parse(include_str!("../../../../tracks/house.toml")).unwrap();
        let mut shapes = Shapes::new(&track, &dress(Look::Workshop));
        let mut kept = 0;
        let presents = shapes.presents(&mut |_| {
            kept += 1;
            Handle::default()
        });
        assert_eq!((presents.len(), kept), (track.item_boxes().len(), 3));
    }
}
