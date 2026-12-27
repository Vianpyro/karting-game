//! The light that does not come from the sun: how open each place is, and the fixed lamps. Worked
//! out once, before the race.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::tasks::AsyncComputeTaskPool;
use sound::Space;

/// Rays from each point.
const RAYS: usize = 32;
/// Nothing further away darkens a point, in metres.
const FAR: f32 = 10.0;
/// Before the rays start, since the solids only follow the road roughly.
const LIFT: f32 = 0.25;
/// How far a lamp is felt, in metres for each square root of its power.
const FELT: f32 = 7.0;
const CELL: f32 = 8.0;
/// Vertices for each task.
const SHARE: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Lamp {
    pub(crate) at: Vec3,
    /// What a surface one metre away gets.
    pub(crate) power: f32,
}

/// What reaches a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ambience {
    /// From 0, enclosed, to 1.
    pub open: f32,
    pub lamps: f32,
}

impl Ambience {
    pub const OPEN: Self = Self {
        open: 1.0,
        lamps: 0.0,
    };
}

pub(crate) struct Surroundings {
    space: Space,
    /// Those felt in each square seen from above.
    lamps: HashMap<IVec2, Vec<Lamp>>,
}

impl Surroundings {
    pub(crate) fn new(space: Space, lamps: impl IntoIterator<Item = Lamp>) -> Self {
        let mut near: HashMap<_, Vec<_>> = HashMap::new();
        for lamp in lamps {
            let reach = Vec2::splat(FELT * lamp.power.sqrt());
            let [low, high] = [-reach, reach].map(|to| square(lamp.at.xz() + to));
            for x in low.x..=high.x {
                for z in low.y..=high.y {
                    near.entry(IVec2::new(x, z)).or_default().push(lamp);
                }
            }
        }
        Self { space, lamps: near }
    }

    pub(crate) fn at(&self, point: Vec3, normal: Vec3) -> Ambience {
        let from = point + normal * LIFT;
        let turn = Quat::from_rotation_arc(Vec3::Y, normal);
        let closed: f32 = dome()
            .filter_map(|way| self.space.hit(from, turn * way, FAR))
            .map(|hit| (1.0 - hit.away / FAR).powi(2))
            .sum();
        let lamps = self.lamps.get(&square(point.xz()));
        Ambience {
            open: 1.0 - closed / RAYS as f32,
            lamps: lamps
                .into_iter()
                .flatten()
                .map(|lamp| self.lit(lamp, from, normal))
                .sum(),
        }
    }

    fn lit(&self, lamp: &Lamp, from: Vec3, normal: Vec3) -> f32 {
        let to = lamp.at - from;
        let away = to.length();
        let edge = 1.0 - away / (FELT * lamp.power.sqrt());
        let facing = normal.dot(to / away.max(1e-3));
        if edge <= 0.0 || facing <= 0.0 || self.space.hit(from, to / away, away).is_some() {
            return 0.0;
        }
        // A lamp is no point, so it never dazzles what touches it.
        lamp.power * facing * edge * edge / (0.5 + away * away)
    }

    /// Writes what reaches each vertex, as the shader reads it.
    pub(crate) async fn soak(self: &Arc<Self>, mesh: &mut Mesh) {
        let part = |attribute| {
            mesh.attribute(attribute)
                .and_then(VertexAttributeValues::as_float3)
                .unwrap_or_default()
        };
        let positions = part(Mesh::ATTRIBUTE_POSITION).iter().copied();
        let points: Vec<_> = positions
            .zip(part(Mesh::ATTRIBUTE_NORMAL).iter().copied())
            .collect();
        let pool = AsyncComputeTaskPool::get_or_init(default);
        let shares: Vec<_> = points
            .chunks(SHARE)
            .map(|share| {
                let (around, share) = (self.clone(), share.to_vec());
                pool.spawn(async move { around.reaching(&share) })
            })
            .collect();
        let mut found = Vec::with_capacity(points.len());
        for share in shares {
            found.extend(share.await);
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, found);
    }

    /// What reaches each of these points, given with their normals.
    fn reaching(&self, points: &[([f32; 3], [f32; 3])]) -> Vec<[f32; 2]> {
        // Faces that touch share their corners.
        let mut known = HashMap::new();
        let each = points.iter().map(|(at, normal)| {
            let key = (at.map(f32::to_bits), normal.map(f32::to_bits));
            *known.entry(key).or_insert_with(|| {
                let found = self.at(Vec3::from_array(*at), Vec3::from_array(*normal));
                [found.open, found.lamps]
            })
        });
        each.collect()
    }
}

fn square(at: Vec2) -> IVec2 {
    (at / CELL).floor().as_ivec2()
}

/// Ways above a surface, more of them where light counts more.
fn dome() -> impl Iterator<Item = Vec3> {
    const GOLDEN: f32 = 2.399_963;
    (0..RAYS).map(|n| {
        let out = (n as f32 + 0.5) / RAYS as f32;
        let (sin, cos) = (n as f32 * GOLDEN).sin_cos();
        let across = out.sqrt();
        Vec3::new(across * cos, (1.0 - out).sqrt(), across * sin)
    })
}

#[cfg(test)]
mod tests {
    use bevy::tasks::block_on;
    use sound::Solid;

    use super::*;

    fn wall() -> Space {
        Space::new(vec![Solid {
            centre: Vec3::new(3.0, 5.0, 0.0),
            half: Vec3::new(1.0, 5.0, 50.0),
            turn: Quat::IDENTITY,
        }])
    }

    #[test]
    fn a_place_beside_a_wall_is_less_open() {
        let place = Surroundings::new(wall(), []);
        let open = |x: f32| place.at(Vec3::new(x, 0.0, 0.0), Vec3::Y).open;
        assert_eq!(open(-20.0), 1.0);
        assert!(open(1.8) < open(-2.0) && open(-2.0) < 1.0);
        assert!((0.5..0.85).contains(&open(1.8)), "{}", open(1.8));
    }

    /// A ceiling at some height, then how open the floor below it is.
    fn open_below(height: f32) -> f32 {
        let ceiling = Solid {
            centre: Vec3::Y * (height + 1.0),
            half: Vec3::new(100.0, 1.0, 100.0),
            turn: Quat::IDENTITY,
        };
        let place = Surroundings::new(Space::new(vec![ceiling]), []);
        place.at(Vec3::ZERO, Vec3::Y).open
    }

    #[test]
    fn a_ceiling_closes_what_it_should() {
        assert!(open_below(LIFT + 0.01) < 0.02);
        // The integral of (1 - 0.5 / y)² over the ways that reach it, for a ceiling at half of FAR.
        let half = open_below(LIFT + FAR / 2.0);
        assert!((half - 0.9034).abs() < 0.01, "{half}");
    }

    #[test]
    fn the_rays_go_up_and_all_around() {
        let mean = dome().sum::<Vec3>() / RAYS as f32;
        assert!(dome().all(|way| way.is_normalized() && way.y > 0.0));
        assert!(
            (mean.y - 2.0 / 3.0).abs() < 0.01 && mean.xz().length() < 0.05,
            "{mean}"
        );
        for quarter in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y] {
            let there = dome().filter(|way| way.xz().normalize().dot(quarter) > 0.7);
            assert!((6..=10).contains(&there.count()), "{quarter}");
        }
    }

    #[test]
    fn a_lamp_fades_and_stays_behind_the_wall() {
        let lamp = Lamp {
            at: Vec3::new(0.0, 2.0, 0.0),
            power: 4.0,
        };
        let place = Surroundings::new(wall(), [lamp]);
        let lamps = |x: f32, normal| place.at(Vec3::new(x, 0.0, 0.0), normal).lamps;
        let below = lamps(0.0, Vec3::Y);
        assert!((below - 0.8596).abs() < 1e-3, "{below}");
        let beside = lamps(-4.0, Vec3::Y);
        assert!((beside - 0.0388).abs() < 1e-3, "{beside}");
        assert_eq!(lamps(-15.0, Vec3::Y), 0.0);

        let far = Vec3::new(100.0, 2.0, 100.0);
        let there = Surroundings::new(wall(), [Lamp { at: far, ..lamp }]);
        assert!(there.at(far.with_y(0.0), Vec3::Y).lamps > 0.5);
        assert_eq!(lamps(5.0, Vec3::Y), 0.0);
        assert_eq!(lamps(0.0, Vec3::NEG_Y), 0.0);
    }

    #[test]
    fn each_vertex_gets_what_reaches_it() {
        let place = Arc::new(Surroundings::new(wall(), []));
        // More vertices than a single task takes.
        let mut ground = Plane3d::default()
            .mesh()
            .size(8.0, 8.0)
            .subdivisions(70)
            .build();
        let vertices = ground.count_vertices();
        assert!(vertices > SHARE);
        block_on(place.soak(&mut ground));
        let Some(VertexAttributeValues::Float32x2(found)) = ground.attribute(Mesh::ATTRIBUTE_UV_1)
        else {
            panic!("nothing was written");
        };
        assert_eq!(found.len(), vertices);
        let sides = ground
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        for (at, [open, _]) in sides.iter().zip(found) {
            assert_eq!(*open, place.at(Vec3::from_array(*at), Vec3::Y).open);
        }
    }
}
