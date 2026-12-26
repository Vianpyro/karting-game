//! The solid boxes that sounds meet, and a tree to find them.

use glam::{Quat, Vec3};

/// A box, turned around its centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solid {
    pub centre: Vec3,
    /// From the centre to each face.
    pub half: Vec3,
    pub turn: Quat,
}

impl Solid {
    /// The box around it that follows the axes.
    fn bounds(&self) -> Bounds {
        let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| (self.turn * axis).abs());
        let reach = x * self.half.x + y * self.half.y + z * self.half.z;
        Bounds {
            low: self.centre - reach,
            high: self.centre + reach,
        }
    }

    /// Where a line enters it and leaves it, in lengths of `way`, and the face it enters by.
    fn crossed(&self, from: Vec3, way: Vec3) -> Option<(f32, f32, Vec3)> {
        let back = self.turn.inverse();
        let (from, way) = (back * (from - self.centre), back * way);
        let bounds = Bounds {
            low: -self.half,
            high: self.half,
        };
        let (near, enter, leave) = bounds.crossed(from, over(way));
        let axis = match enter {
            _ if enter == near.x => Vec3::X,
            _ if enter == near.y => Vec3::Y,
            _ => Vec3::Z,
        };
        let face = self.turn * (axis * -way.dot(axis).signum());
        (enter < leave).then_some((enter, leave, face))
    }
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    low: Vec3,
    high: Vec3,
}

impl Bounds {
    fn with(self, other: Self) -> Self {
        Self {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }

    /// Where a line reaches each axis, then where it enters and leaves. `over` is 1 over its way.
    fn crossed(&self, from: Vec3, over: Vec3) -> (Vec3, f32, f32) {
        let (a, b) = ((self.low - from) * over, (self.high - from) * over);
        let near = a.min(b);
        // An edge belongs to its solid, or a ray would slip between two that touch.
        let far = a.max(b) + 1e-9 * over.abs();
        (near, near.max_element(), far.min_element())
    }
}

/// 1 over each axis. Never infinite, since a ray along a face would multiply that by 0.
fn over(way: Vec3) -> Vec3 {
    way.recip().clamp(Vec3::splat(-1e20), Vec3::splat(1e20))
}

#[derive(Debug)]
enum Node {
    Leaf(usize),
    /// Its first branch follows it.
    Fork {
        second: usize,
    },
}

/// Where a ray stops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// In metres.
    pub away: f32,
    /// Which way the surface faces.
    pub face: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Wall {
    /// In metres. Solids that overlap count twice.
    pub(crate) matter: f32,
    /// Where it begins and where it ends.
    pub(crate) ends: [Vec3; 2],
}

/// The scenery as sounds meet it.
#[derive(Debug, Default)]
pub struct Space {
    solids: Vec<Solid>,
    nodes: Vec<(Bounds, Node)>,
}

impl Space {
    pub fn new(solids: Vec<Solid>) -> Self {
        let mut leaves: Vec<_> = solids.iter().map(Solid::bounds).enumerate().collect();
        let mut nodes = Vec::with_capacity(2 * solids.len());
        grow(&mut leaves, &mut nodes);
        Self { solids, nodes }
    }

    /// The first solid that a ray enters. One that starts inside a solid leaves it freely.
    pub fn hit(&self, from: Vec3, way: Vec3, reach: f32) -> Option<Hit> {
        let mut nearest: Option<Hit> = None;
        self.visit(from, way, reach, |enter, _, face| {
            if enter >= 0.0 {
                nearest = Some(Hit { away: enter, face });
            }
            nearest.map_or(reach, |hit| hit.away)
        });
        nearest
    }

    /// Whether nothing is between two points.
    pub(crate) fn is_clear(&self, from: Vec3, to: Vec3) -> bool {
        self.wall(from, to).is_none()
    }

    /// What stands between two points.
    pub(crate) fn wall(&self, from: Vec3, to: Vec3) -> Option<Wall> {
        let length = from.distance(to);
        let way = (to - from).normalize_or(Vec3::Y);
        let (mut matter, mut first, mut last) = (0.0, length, 0.0_f32);
        self.visit(from, way, length, |enter, leave, _| {
            let (enter, leave) = (enter.max(0.0), leave.min(length));
            matter += leave - enter;
            first = first.min(enter);
            last = last.max(leave);
            length
        });
        (matter > 0.0).then(|| Wall {
            matter,
            ends: [first, last].map(|away| from + way * away),
        })
    }

    /// Shows each solid on a ray, in any order. The answer is how far is still worth looking.
    fn visit(
        &self,
        from: Vec3,
        way: Vec3,
        mut reach: f32,
        mut meet: impl FnMut(f32, f32, Vec3) -> f32,
    ) {
        let over = over(way);
        // Deep enough for any tree cut in halves.
        let mut waiting = [0; 32];
        let mut count = usize::from(!self.nodes.is_empty());
        while count > 0 {
            count -= 1;
            let at = waiting[count];
            let (bounds, node) = &self.nodes[at];
            let (_, enter, leave) = bounds.crossed(from, over);
            if enter > leave || leave < 0.0 || enter > reach {
                continue;
            }
            match node {
                Node::Leaf(solid) => {
                    let crossed = self.solids[*solid].crossed(from, way);
                    if let Some((enter, leave, face)) = crossed
                        && leave > 0.0
                        && enter < reach
                    {
                        reach = meet(enter, leave, face);
                    }
                }
                Node::Fork { second } => {
                    waiting[count] = *second;
                    waiting[count + 1] = at + 1;
                    count += 2;
                }
            }
        }
    }
}

/// Cuts the solids in halves along their longest side, again and again.
fn grow(leaves: &mut [(usize, Bounds)], nodes: &mut Vec<(Bounds, Node)>) {
    let Some(bounds) = leaves.iter().map(|(_, b)| *b).reduce(Bounds::with) else {
        return;
    };
    if let [(solid, _)] = leaves {
        nodes.push((bounds, Node::Leaf(*solid)));
        return;
    }
    let middle = |b: &Bounds| b.low + b.high;
    let axis = (bounds.high - bounds.low).max_position();
    leaves.sort_by(|(_, a), (_, b)| middle(a)[axis].total_cmp(&middle(b)[axis]));
    let at = nodes.len();
    nodes.push((bounds, Node::Fork { second: 0 }));
    let (first, second) = leaves.split_at_mut(leaves.len() / 2);
    grow(first, nodes);
    nodes[at].1 = Node::Fork {
        second: nodes.len(),
    };
    grow(second, nodes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Dice;

    fn cube(centre: Vec3, half: Vec3) -> Solid {
        Solid {
            centre,
            half,
            turn: Quat::IDENTITY,
        }
    }

    #[test]
    fn a_ray_stops_at_the_nearest_face() {
        let near = cube(Vec3::X * 5.0, Vec3::ONE);
        let far = cube(Vec3::X * 9.0, Vec3::ONE);
        let space = Space::new(vec![far, near]);
        let hit = |from, way, reach| space.hit(from, way, reach);
        let there = Hit {
            away: 4.0,
            face: Vec3::NEG_X,
        };
        assert_eq!(hit(Vec3::ZERO, Vec3::X, 50.0), Some(there));
        assert_eq!(hit(Vec3::ZERO, Vec3::X, 3.9), None);
        assert_eq!(hit(Vec3::ZERO, Vec3::NEG_X, 50.0), None);
        assert_eq!(hit(Vec3::Y * 1.1, Vec3::X, 50.0), None);
        let from_inside = hit(near.centre, Vec3::X, 50.0).unwrap();
        assert_eq!(from_inside.away, 3.0);
        let along_an_edge = hit(Vec3::new(4.0, 9.0, 1.0), Vec3::NEG_Y, 50.0);
        assert_eq!(along_an_edge.map(|hit| hit.away), Some(8.0));
        assert_eq!(Space::default().hit(Vec3::ZERO, Vec3::X, 50.0), None);
    }

    #[test]
    fn each_face_looks_outwards() {
        let space = Space::new(vec![cube(Vec3::ZERO, Vec3::new(1.0, 2.0, 3.0))]);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            for face in [axis, -axis] {
                let hit = space.hit(face * 9.0 + 0.1, -face, 50.0).unwrap();
                assert_eq!(hit.face, face);
            }
        }
    }

    #[test]
    fn a_turned_solid_shows_its_turned_face() {
        let eighth = std::f32::consts::FRAC_PI_4;
        let space = Space::new(vec![Solid {
            turn: Quat::from_rotation_y(eighth),
            ..cube(Vec3::X * 5.0, Vec3::ONE)
        }]);
        let hit = space.hit(Vec3::Z * 0.5, Vec3::X, 50.0).unwrap();
        assert!((hit.away - (5.0 - 2.0_f32.sqrt() + 0.5)).abs() < 1e-4);
        let face = Vec3::new(-eighth.sin(), 0.0, eighth.cos());
        assert!(hit.face.distance(face) < 1e-4, "{}", hit.face);
    }

    #[test]
    fn a_wall_has_a_thickness_and_two_ends() {
        let wall = |x, half| cube(Vec3::X * x, Vec3::new(half, 5.0, 5.0));
        let space = Space::new(vec![wall(3.0, 0.5), wall(7.0, 1.0)]);
        let between = |to| space.wall(Vec3::ZERO, Vec3::X * to);
        let of = |matter, ends: [f32; 2]| {
            let ends = ends.map(|x| Vec3::X * x);
            Some(Wall { matter, ends })
        };
        assert_eq!(between(10.0), of(3.0, [2.5, 8.0]));
        assert_eq!(between(5.0), of(1.0, [2.5, 3.5]));
        assert_eq!(between(7.0), of(2.0, [2.5, 7.0]));
        assert_eq!(between(2.0), None);
        assert!(space.is_clear(Vec3::X * 4.0, Vec3::X * 5.0));
        assert!(!space.is_clear(Vec3::X * 4.0, Vec3::X * 7.0));
    }

    #[test]
    fn the_tree_finds_what_a_search_of_every_solid_finds() {
        let mut dice = Dice::new(5);
        let mut point = |size: f32| Vec3::from_array(std::array::from_fn(|_| dice.noise() * size));
        let solids: Vec<_> = (0..200)
            .map(|_| Solid {
                centre: point(50.0),
                half: point(3.0).abs() + 0.1,
                turn: Quat::from_scaled_axis(point(3.0)),
            })
            .collect();
        let space = Space::new(solids.clone());
        let mut hits = 0;
        for _ in 0..2000 {
            let (from, way) = (point(60.0), point(1.0).normalize());
            let every = solids.iter().filter_map(|solid| solid.crossed(from, way));
            let nearest = every
                .filter(|(enter, ..)| (0.0..80.0).contains(enter))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let found = space.hit(from, way, 80.0);
            assert_eq!(found.map(|hit| hit.away), nearest.map(|(enter, ..)| enter));
            hits += usize::from(found.is_some());
        }
        assert!((100..1800).contains(&hits), "{hits}");
    }
}
