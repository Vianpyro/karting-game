//! The toys that dress a track, each one made of a few parts.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, FRAC_PI_4};

use glam::{Quat, Vec2, Vec3};
use sound::Solid;
use track::{FLOOR, Object, ObjectKind, Paint};

/// What a part is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuff {
    Lacquer(Paint),
    Ceramic(Paint),
    Card(Paint),
    Thread(Paint),
    Wood,
    Paper,
    Tea,
}

/// A shape turned on a lathe.
#[derive(Clone, Copy, Debug)]
pub struct Turned {
    pub foot: Vec3,
    /// From upright.
    pub turn: Quat,
    /// Faces around it.
    pub sides: u32,
    /// How far from its axis it is, then how high, from the bottom to the top.
    pub outline: [Vec2; 2],
}

#[derive(Clone, Copy, Debug)]
pub enum Form {
    Straight(Solid),
    Turned(Turned),
}

#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub form: Form,
    pub stuff: Stuff,
}

impl Part {
    /// Boxes that stay within it, or the light around it would be blocked.
    pub(crate) fn solids(&self) -> impl Iterator<Item = Solid> {
        let (straight, turned) = match self.form {
            Form::Straight(solid) => (Some(solid), None),
            Form::Turned(turned) => (None, Some(turned)),
        };
        let boxes = turned.into_iter().flat_map(|part| {
            let [bottom, top] = part.outline;
            // Seen from above, the corners of a box are on the rim. The next one fills its sides.
            let side = bottom.x.min(top.x) * FRAC_1_SQRT_2;
            let height = top.y - bottom.y;
            let solid = move |turn: f32| Solid {
                centre: part.foot + part.turn * Vec3::Y * (bottom.y + height / 2.0),
                half: Vec3::new(side, height / 2.0, side),
                turn: part.turn * Quat::from_rotation_y(turn),
            };
            [solid(0.0), solid(FRAC_PI_4)]
        });
        // The tip of a pencil has no room for a box.
        let is_solid = |solid: &Solid| solid.half.min_element() > 0.0;
        straight.into_iter().chain(boxes).filter(is_solid)
    }
}

/// Builds in a box one metre high on the origin, then puts it in its place.
struct Workbench {
    foot: Vec3,
    turn: Quat,
    size: f32,
    parts: Vec<Part>,
}

impl Workbench {
    fn cut(&mut self, stuff: Stuff, middle: Vec3, half: Vec3, turn: f32) {
        let form = Form::Straight(Solid {
            centre: self.foot + self.turn * (middle * self.size),
            half: half * self.size,
            turn: self.turn * Quat::from_rotation_y(turn),
        });
        self.parts.push(Part { form, stuff });
    }

    /// Each point is a radius and a height above `foot`.
    fn spin(
        &mut self,
        stuff: Stuff,
        sides: u32,
        (foot, lean): (Vec3, Quat),
        outline: [(f32, f32); 2],
    ) {
        let form = Form::Turned(Turned {
            foot: self.foot + self.turn * (foot * self.size),
            turn: self.turn * lean,
            sides,
            outline: outline.map(|(radius, height)| Vec2::new(radius, height) * self.size),
        });
        self.parts.push(Part { form, stuff });
    }
}

const ROUND: u32 = 32;
const UPRIGHT: (Vec3, Quat) = (Vec3::ZERO, Quat::IDENTITY);

pub fn parts(object: &Object) -> Vec<Part> {
    let mut bench = Workbench {
        foot: Vec3::new(object.at.x, FLOOR, object.at.y),
        turn: Quat::from_rotation_y(object.turn.to_radians()),
        size: object.size,
        parts: Vec::new(),
    };
    let paint = object.paint;
    match object.kind {
        ObjectKind::Cube => cube(&mut bench, paint, 0.0, 1.0, 0.0),
        ObjectKind::Tower => {
            cube(&mut bench, paint, 0.0, 0.36, 0.0);
            cube(&mut bench, paint.next(3), 0.36, 0.33, 0.5);
            cube(&mut bench, paint.next(5), 0.69, 0.31, -0.3);
        }
        ObjectKind::Pencil => {
            let lacquer = Stuff::Lacquer(paint);
            bench.spin(lacquer, 6, UPRIGHT, [(0.06, 0.0), (0.06, 0.84)]);
            bench.spin(Stuff::Wood, 12, UPRIGHT, [(0.056, 0.84), (0.02, 0.95)]);
            bench.spin(lacquer, 12, UPRIGHT, [(0.02, 0.95), (0.0, 1.0)]);
        }
        ObjectKind::Books => {
            let pile = [(0.28, 0.0), (0.22, 0.35), (0.3, -0.2), (0.2, 0.15)];
            let mut bottom = 0.0;
            for (i, (thick, turn)) in pile.into_iter().enumerate() {
                book(&mut bench, paint.next(i * 3), bottom, thick, turn);
                bottom += thick;
            }
        }
        ObjectKind::Cup => cup(&mut bench, paint),
        ObjectKind::Button => button(&mut bench, paint),
        ObjectKind::Reel => {
            for bottom in [0.0, 0.86] {
                let rim = [(0.44, bottom), (0.44, bottom + 0.14)];
                bench.spin(Stuff::Wood, ROUND, UPRIGHT, rim);
            }
            bench.spin(
                Stuff::Thread(paint),
                ROUND,
                UPRIGHT,
                [(0.36, 0.14), (0.36, 0.86)],
            );
        }
    }
    bench.parts
}

/// Painted, with a face of wood on each side.
fn cube(bench: &mut Workbench, paint: Paint, bottom: f32, side: f32, turn: f32) {
    let middle = Vec3::Y * (bottom + side / 2.0);
    let half = side / 2.0;
    bench.cut(
        Stuff::Lacquer(paint),
        middle,
        Vec3::splat(half * 0.98),
        turn,
    );
    for out in Vec3::AXES {
        let face = Vec3::splat(half * 0.74) + out * half * 0.26;
        bench.cut(Stuff::Wood, middle, face, turn);
    }
}

/// Lies on its side, with its back towards +X.
fn book(bench: &mut Workbench, paint: Paint, bottom: f32, thick: f32, turn: f32) {
    const HALF: Vec2 = Vec2::new(0.45, 0.62);
    let cover = Stuff::Card(paint);
    let board = 0.025;
    let turned = Quat::from_rotation_y(turn);
    for middle in [bottom + board, bottom + thick - board] {
        let half = Vec3::new(HALF.x, board, HALF.y);
        bench.cut(cover, Vec3::Y * middle, half, turn);
    }
    let middle = bottom + thick / 2.0;
    let back = turned * Vec3::X * (HALF.x - board) + Vec3::Y * middle;
    bench.cut(cover, back, Vec3::new(board, thick / 2.0, HALF.y), turn);
    let pages = Vec3::new(HALF.x - 0.04, thick / 2.0 - 2.0 * board, HALF.y - 0.04);
    bench.cut(Stuff::Paper, Vec3::Y * middle, pages, turn);
}

/// Full to the brim.
fn cup(bench: &mut Workbench, paint: Paint) {
    let glaze = Stuff::Ceramic(paint);
    bench.spin(glaze, ROUND, UPRIGHT, [(0.32, 0.0), (0.32, 0.05)]);
    bench.spin(glaze, ROUND, UPRIGHT, [(0.36, 0.05), (0.48, 0.3)]);
    bench.spin(glaze, ROUND, UPRIGHT, [(0.48, 0.3), (0.5, 0.98)]);
    bench.spin(Stuff::Tea, ROUND, UPRIGHT, [(0.45, 0.9), (0.45, 1.0)]);
    let post = Vec3::new(0.035, 0.24, 0.07);
    bench.cut(glaze, Vec3::new(0.72, 0.55, 0.0), post, 0.0);
    for height in [0.34, 0.76] {
        let bar = Vec3::new(0.14, 0.035, 0.07);
        bench.cut(glaze, Vec3::new(0.6, height, 0.0), bar, 0.0);
    }
}

/// Its two faces look towards +Z and -Z.
fn button(bench: &mut Workbench, paint: Paint) {
    let lying = Quat::from_rotation_x(FRAC_PI_2);
    let through = |x: f32, y: f32, depth: f32| (Vec3::new(x, 0.5 + y, -depth / 2.0), lying);
    let glaze = Stuff::Lacquer(paint);
    bench.spin(
        glaze,
        ROUND,
        through(0.0, 0.0, 0.16),
        [(0.5, 0.0), (0.5, 0.16)],
    );
    bench.spin(
        Stuff::Lacquer(paint.next(7)),
        ROUND,
        through(0.0, 0.0, 0.18),
        [(0.38, 0.0), (0.38, 0.18)],
    );
    for (x, y) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
        let hole = through(x * 0.12, y * 0.12, 0.19);
        bench.spin(Stuff::Tea, 10, hole, [(0.065, 0.0), (0.065, 0.19)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(kind: ObjectKind, turn: f32) -> Object {
        Object {
            kind,
            paint: Paint::Red,
            at: Vec2::new(30.0, -20.0),
            turn,
            size: 7.0,
        }
    }

    /// The corners of its boxes, and points all around what is turned.
    fn corners(part: &Part) -> Vec<Vec3> {
        match part.form {
            Form::Straight(solid) => (0..8)
                .map(|n| {
                    let side = |bit: u32| if n >> bit & 1 == 0 { -1.0 } else { 1.0 };
                    let corner = solid.half * Vec3::new(side(0), side(1), side(2));
                    solid.centre + solid.turn * corner
                })
                .collect(),
            Form::Turned(part) => (0..64)
                .flat_map(|n| {
                    let around = Quat::from_rotation_y(n as f32 / 10.0);
                    part.outline
                        .map(|at| part.foot + part.turn * around * Vec3::new(at.x, at.y, 0.0))
                })
                .collect(),
        }
    }

    #[test]
    fn an_object_fills_the_room_it_is_given_and_no_more() {
        for kind in ObjectKind::ALL {
            for turn in [0.0, 77.0] {
                let object = object(kind, turn);
                let points: Vec<_> = parts(&object).iter().flat_map(corners).collect();
                let away = |at: &Vec3| Vec2::new(at.x, at.z).distance(object.at);
                let radius = points.iter().map(away).fold(0.0, f32::max);
                let share = radius / object.radius();
                assert!((0.8..=1.0).contains(&share), "{kind:?}: {share}");
                let heights = points.iter().map(|at| at.y - FLOOR);
                let (low, high) = heights.fold((f32::MAX, f32::MIN), |(low, high), y| {
                    (low.min(y), high.max(y))
                });
                assert!(
                    low.abs() < 0.02 && (high - object.size).abs() < 0.08,
                    "{kind:?}: {low} {high}"
                );
            }
        }
    }

    #[test]
    fn the_boxes_of_a_round_part_stay_inside_it() {
        for kind in ObjectKind::ALL {
            for part in parts(&object(kind, 30.0)) {
                let Form::Turned(turned) = part.form else {
                    continue;
                };
                let widest = turned.outline[0].x.max(turned.outline[1].x);
                for solid in part.solids() {
                    let form = Form::Straight(solid);
                    for corner in corners(&Part { form, ..part }) {
                        let own = turned.turn.inverse() * (corner - turned.foot);
                        assert!(Vec2::new(own.x, own.z).length() < widest + 1e-3);
                        let [low, high] = turned.outline.map(|at| at.y);
                        assert!((low - 1e-3..high + 1e-3).contains(&own.y));
                    }
                }
            }
        }
    }

    #[test]
    fn every_object_is_solid() {
        for kind in ObjectKind::ALL {
            let count = parts(&object(kind, 0.0))
                .iter()
                .flat_map(Part::solids)
                .count();
            assert!(count > 0, "{kind:?}");
        }
    }
}
