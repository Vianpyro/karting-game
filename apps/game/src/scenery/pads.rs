//! The mats that give a boost. Their arrows roll forward, and flash when a kart takes the boost.

use bevy::prelude::*;
use sim::{Race, TICKS_PER_SECOND};
use track::Track;

use super::{Dress, coated, join};
use crate::dress::BRASS;
use crate::matter::Matter;
use crate::on_screen::OnScreen;

/// Half of a mat, which goes deep enough into a road that bends under it.
const MAT: Vec3 = Vec3::new(1.2, 0.12, 1.4);
/// How much of it is above the road.
const TOP: f32 = 0.045;
/// Width of the brass around it.
const FRAME: f32 = 0.13;
/// How far the brass and the arrows stand out of it.
const RELIEF: f32 = 0.025;

const ARROWS: usize = 3;
/// Metres per second.
const ROLLS: f32 = 1.3;
/// Seconds during which the arrows are larger and brighter after a kart passed.
const FLASH: f32 = 0.35;
/// How far a kart goes from a mat while it flashes, in metres.
const NEAR: f32 = 18.0;

#[derive(Clone, Copy, Component, Debug)]
pub(crate) struct Arrow {
    pad: usize,
    place: usize,
}

/// What every arrow looks like, and what those of a kart that passes do.
#[derive(Clone, Debug, Resource)]
pub(crate) struct Arrows {
    calm: Handle<Mesh>,
    bright: Handle<Mesh>,
}

type Laid = (Mesh3d, Transform);

pub(super) struct Pads {
    mat: Mesh,
    arrows: [Mesh; 2],
    places: Vec<Transform>,
}

impl Pads {
    pub(super) fn new(track: &Track, dress: &Dress) -> Self {
        let (color, matter) = dress.boost;
        let bright = (color.to_linear() * 3.5).with_alpha(1.0).into();
        Self {
            mat: mat(),
            arrows: [color, bright].map(|color| arrow((color, matter))),
            places: track.boost_pads().iter().map(lie).collect(),
        }
    }

    pub(super) fn lay(
        self,
        keep: &mut impl FnMut(Mesh) -> Handle<Mesh>,
    ) -> (Arrows, Vec<Laid>, Vec<(Arrow, Laid)>) {
        let mat = keep(self.mat);
        let [calm, bright] = self.arrows.map(keep);
        let mats = self.places.iter().map(|at| (Mesh3d(mat.clone()), *at));
        let arrows = self.places.iter().enumerate().flat_map(|(pad, at)| {
            (0..ARROWS).map({
                let calm = &calm;
                move |place| (Arrow { pad, place }, (Mesh3d(calm.clone()), *at))
            })
        });
        let (mats, arrows) = (mats.collect(), arrows.collect());
        (Arrows { calm, bright }, mats, arrows)
    }
}

/// The middle of the top of a mat.
fn lie(pad: &track::Sample) -> Transform {
    Transform::from_translation(pad.position + pad.up() * TOP).looking_to(pad.forward, pad.up())
}

fn mat() -> Mesh {
    let brass = (BRASS, Matter::Metal);
    let slab = |half: Vec3, at: Vec3| Mesh::from(Cuboid::from_size(2.0 * half)).translated_by(at);
    let rubber = (Color::srgb(0.09, 0.08, 0.1), Matter::Rubber);
    let ground = coated(slab(MAT, Vec3::NEG_Y * MAT.y), rubber);
    let deep = (MAT.y + RELIEF) / 2.0;
    let low = RELIEF - deep;
    let bars = [-1.0, 1.0].into_iter().flat_map(|side| {
        let along = Vec3::new(FRAME / 2.0, deep, MAT.z);
        let across = Vec3::new(MAT.x - FRAME, deep, FRAME / 2.0);
        [
            slab(along, Vec3::new(side * (MAT.x - along.x), low, 0.0)),
            slab(across, Vec3::new(0.0, low, side * (MAT.z - across.z))),
        ]
    });
    let corners = [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)];
    let screws = corners.into_iter().enumerate().flat_map(|(n, (x, z))| {
        let at = Vec3::new(x * (MAT.x - FRAME / 2.0), RELIEF, z * (MAT.z - FRAME / 2.0));
        let head = Cylinder::new(0.045, 0.024).mesh().resolution(12).build();
        let slot = Mesh::from(Cuboid::new(0.07, 0.004, 0.014))
            .rotated_by(Quat::from_rotation_y(0.4 + 1.1 * n as f32))
            .translated_by(Vec3::Y * 0.0125);
        [
            coated(head.translated_by(at), (BRASS, Matter::Metal)),
            coated(slot.translated_by(at), (Color::BLACK, Matter::Rubber)),
        ]
    });
    join(
        std::iter::once(ground)
            .chain(bars.map(|bar| coated(bar, brass)))
            .chain(screws),
    )
}

/// Points forward.
fn arrow(coat: super::Coat) -> Mesh {
    let (arm, turn) = (Vec3::new(1.0, RELIEF, 0.24), 0.6_f32);
    let arms = [-1.0, 1.0].map(|side: f32| {
        let reach = arm.x / 2.0 * turn.cos() - 0.05;
        Mesh::from(Cuboid::from_size(arm))
            .rotated_by(Quat::from_rotation_y(-side * turn))
            .translated_by(Vec3::new(side * reach, 0.0, 0.0))
    });
    join(arms.map(|arm| coated(arm, coat)))
}

/// Where an arrow is along its mat, from -1 behind to 1 in front, at this time.
fn rolled(place: usize, now: f32) -> f32 {
    let step = now * ROLLS / (2.0 * MAT.z) + place as f32 / ARROWS as f32;
    2.0 * step.rem_euclid(1.0) - 1.0
}

/// How much of the flash of a mat is left, from 1 when a kart has just left it.
fn flash(race: &Race, pad: &track::Sample, late: f32) -> f32 {
    let karts = race.karts().filter(|(_, kart)| {
        let position = kart.body().position;
        position.distance_squared(pad.position) < NEAR * NEAR
    });
    let left = karts.map(|(id, kart)| {
        let since = race.tuning_of(id).pad_boost - kart.boost_left(race.tick()) - late;
        // A longer boost comes from elsewhere.
        if since < -0.02 {
            0.0
        } else {
            1.0 - since / FLASH
        }
    });
    left.fold(0.0, f32::max).min(1.0)
}

pub(crate) fn roll(
    on_screen: OnScreen,
    (shapes, fixed): (Res<Arrows>, Res<Time<Fixed>>),
    mut arrows: Query<(&Arrow, &mut Transform, &mut Mesh3d)>,
) {
    let Some(seen) = on_screen.seen() else { return };
    let (race, late) = (seen.race(), 1.0 - fixed.overstep_fraction());
    let late = late / TICKS_PER_SECOND as f32;
    let now = race.clock() - late;
    let pads = race.track().boost_pads().iter();
    let pads: Vec<_> = pads.map(|pad| (lie(pad), flash(race, pad, late))).collect();
    for (arrow, mut at, mut shape) in &mut arrows {
        let Some((mat, flash)) = pads.get(arrow.pad) else {
            continue;
        };
        let along = rolled(arrow.place, now);
        // It comes out of the brass behind and goes under the one in front.
        let size = ((1.0 - along.abs()) / 0.3).min(1.0);
        let reach = MAT.z - FRAME - 0.3;
        let middle = Vec3::new(0.0, 0.0, 0.12 - along * reach);
        *at = *mat
            * Transform::from_translation(middle).with_scale(Vec3::new(
                size,
                1.0 + 2.0 * flash,
                size * (1.0 + 0.25 * flash),
            ));
        let wanted = if *flash > 0.0 {
            &shapes.bright
        } else {
            &shapes.calm
        };
        shape.set_if_neq(Mesh3d(wanted.clone()));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::iter;

    use super::*;
    use crate::scenery::dress;
    use crate::settings::Look;

    fn house() -> Track {
        Track::parse(include_str!("../../../../tracks/house.toml")).unwrap()
    }

    #[test]
    fn a_mat_lies_over_the_road_and_never_in_it() {
        let track = house();
        let ways = || iter::once(track::Way::Lap).chain(track.openings().map(|(way, _)| way));
        for pad in track.boost_pads() {
            let spots = ways().flat_map(|way| {
                (0..track.length() as u32).map(move |distance| track::Spot {
                    distance: distance as f32,
                    way,
                })
            });
            let gap = |spot: &track::Spot| track.at(*spot).position.distance(pad.position);
            let near = spots.min_by(|a, b| gap(a).total_cmp(&gap(b))).unwrap();
            for (x, z) in [-1.0, 0.0, 1.0]
                .into_iter()
                .flat_map(|x| [-1.0, 0.0, 1.0].map(|z| (x, z)))
            {
                let top = lie(pad).transform_point(MAT * Vec3::new(x, 0.0, z));
                let height = track.place(top, near).height;
                assert!((0.005..0.1).contains(&height), "{near:?} {x} {z}: {height}");
            }
        }
    }

    #[test]
    fn arrows_go_forward_one_behind_the_other() {
        let (before, after) = (rolled(1, 0.1), rolled(1, 0.2));
        assert!(after > before);
        let mut all: Vec<_> = (0..ARROWS).map(|place| rolled(place, 7.3)).collect();
        all.sort_by(f32::total_cmp);
        let apart = 2.0 / ARROWS as f32;
        assert!(
            all.windows(2)
                .all(|two| (two[1] - two[0] - apart).abs() < 1e-3)
        );
        assert!(all.iter().all(|along| (-1.0..=1.0).contains(along)));
    }

    #[test]
    fn an_arrow_stays_within_the_brass() {
        let shape = arrow(dress(Look::Workshop).boost);
        let half = crate::sunlight::positions(&shape)
            .iter()
            .fold(Vec3::ZERO, |half, at| half.max(Vec3::from(*at).abs()));
        assert!(half.x < MAT.x - FRAME, "{half}");
    }

    #[test]
    fn a_mat_flashes_when_a_kart_takes_its_boost() {
        let track = std::sync::Arc::new(house());
        let grid = sim::GridSize::new(1).unwrap();
        let mut race = Race::new(track, grid, sim::Tuning::default(), sim::Items::PutAway);
        while race.clock() < 0.1 {
            race.step(|_| input::DriveInput::default());
        }
        let pad = race.track().boost_pads()[0];
        assert_eq!(flash(&race, &pad, 0.0), 0.0);
        let kart = race.grid().kart(0).unwrap();
        let near = (0..race.track().length() as u32).map(|d| d as f32);
        let gap = |d: &f32| race.track().at(*d).position.distance(pad.position);
        let near = near.min_by(|a, b| gap(a).total_cmp(&gap(b))).unwrap();
        race.place(kart, near);
        race.step(|_| input::DriveInput::default());
        assert!(flash(&race, &pad, 0.0) > 0.9);
    }
}
