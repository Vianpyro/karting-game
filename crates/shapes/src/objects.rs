//! The toys and the furniture that dress a track, each made of a few parts.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, FRAC_PI_4, PI};

use glam::{Quat, Vec2, Vec3};
use sound::Solid;
use track::{Masonry, Object, ObjectKind, Paint, Pose, Prop, PropKind, Tint};

use crate::funfair;

/// What a part is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuff {
    Lacquer(Paint),
    Ceramic(Paint),
    Card(Paint),
    Thread(Paint),
    Wood,
    /// Of furniture.
    Varnish,
    Paper,
    Tea,
    Cardboard,
    Tape,
    Leaf,
    Brass,
    /// With the daylight behind it, or the night.
    Glass,
    /// Of a lamp, which is only lit by night.
    Glow(Tint),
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
pub(crate) struct Workbench {
    foot: Vec3,
    turn: Quat,
    size: f32,
    pub(crate) parts: Vec<Part>,
}

impl Workbench {
    pub(crate) fn new(foot: Vec3, turn: Quat, size: f32) -> Self {
        Self {
            foot,
            turn,
            size,
            parts: Vec::new(),
        }
    }

    pub(crate) fn cut(&mut self, stuff: Stuff, middle: Vec3, half: Vec3, turn: f32) {
        self.lean(stuff, middle, half, Quat::from_rotation_y(turn));
    }

    pub(crate) fn lean(&mut self, stuff: Stuff, middle: Vec3, half: Vec3, turn: Quat) {
        let form = Form::Straight(Solid {
            centre: self.foot + self.turn * (middle * self.size),
            half: half * self.size,
            turn: self.turn * turn,
        });
        self.parts.push(Part { form, stuff });
    }

    /// One metre across, from the bottom to the top.
    pub(crate) fn ball(&mut self, sides: u32, stuff: impl Fn(usize) -> Stuff) {
        const RINGS: usize = 8;
        let at = |ring: usize| {
            let (sin, cos) = (ring as f32 / RINGS as f32 * PI).sin_cos();
            (0.5 * sin, 0.5 - 0.5 * cos)
        };
        for ring in 0..RINGS {
            self.spin(stuff(ring), sides, UPRIGHT, [at(ring), at(ring + 1)]);
        }
    }

    /// Each point is a radius and a height above `foot`.
    pub(crate) fn spin(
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

pub(crate) const ROUND: u32 = 32;
pub(crate) const UPRIGHT: (Vec3, Quat) = (Vec3::ZERO, Quat::IDENTITY);

pub fn parts(object: &Object) -> Vec<Part> {
    let foot = Vec3::new(object.at.x, object.base, object.at.y);
    let turn = Quat::from_rotation_y(object.turn.to_radians());
    let (foot, turn) = match object.pose {
        Pose::Standing => (foot, turn),
        // Its height goes along the floor.
        Pose::Lying => {
            let middle = Vec3::new(0.0, (object.top() - object.base) / 2.0, -object.size / 2.0);
            (
                foot + turn * middle,
                turn * Quat::from_rotation_x(FRAC_PI_2),
            )
        }
    };
    let mut bench = Workbench::new(foot, turn, object.size);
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
                let half = Vec2::new(0.95 - 0.05 * i as f32, 1.24 - 0.09 * i as f32);
                book(&mut bench, paint.next(i * 3), (bottom, thick), half, turn);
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
        ObjectKind::Ball => {
            let stuff = |ring: usize| {
                let is_band = (3..5).contains(&ring);
                Stuff::Lacquer(if is_band { Paint::Cream } else { paint })
            };
            bench.ball(20, stuff);
        }
        ObjectKind::Plate => {
            let glaze = Stuff::Ceramic(Paint::Cream);
            bench.spin(glaze, ROUND, UPRIGHT, [(3.0, 0.0), (5.4, 0.7)]);
            bench.spin(
                Stuff::Ceramic(paint),
                ROUND,
                UPRIGHT,
                [(5.4, 0.7), (5.4, 0.9)],
            );
            bench.spin(glaze, ROUND, UPRIGHT, [(4.7, 0.7), (4.7, 1.0)]);
        }
        ObjectKind::Packet => packet(&mut bench, paint),
        ObjectKind::Carton => carton(&mut bench, paint, 0.0, 1.0, Vec2::new(0.6, 0.46), 0.0),
        ObjectKind::Crate => opened(&mut bench, paint),
        ObjectKind::Roll => {
            bench.spin(
                Stuff::Thread(paint),
                20,
                UPRIGHT,
                [(0.06, 0.004), (0.06, 0.996)],
            );
            bench.spin(Stuff::Paper, 20, UPRIGHT, [(0.045, 0.0), (0.045, 1.0)]);
        }
        ObjectKind::Frame => frame(&mut bench, paint),
        ObjectKind::Plant => plant(&mut bench, paint),
        ObjectKind::Lamp => {
            bench.spin(Stuff::Brass, ROUND, UPRIGHT, [(0.12, 0.0), (0.12, 0.02)]);
            bench.spin(Stuff::Brass, 10, UPRIGHT, [(0.01, 0.02), (0.01, 0.8)]);
            bench.spin(
                Stuff::Thread(paint),
                ROUND,
                UPRIGHT,
                [(0.16, 0.78), (0.1, 1.0)],
            );
        }
        ObjectKind::Table => {
            let slab = Vec3::new(2.4, 0.06, 3.1);
            bench.cut(Stuff::Varnish, Vec3::Y * 0.94, slab, 0.0);
            for (x, z) in CORNERS {
                let leg = Vec3::new(x * 2.15, 0.44, z * 2.85);
                bench.cut(Stuff::Varnish, leg, Vec3::new(0.14, 0.44, 0.14), 0.0);
            }
        }
        ObjectKind::Sofa => sofa(&mut bench, paint),
        ObjectKind::Shelf => shelf(&mut bench, paint),
        ObjectKind::Desk => funfair::desk(&mut bench, paint),
        ObjectKind::Chair => funfair::chair(&mut bench, paint),
        ObjectKind::Bed => funfair::bed(&mut bench, paint),
        ObjectKind::Wardrobe => funfair::wardrobe(&mut bench, paint),
        ObjectKind::Pillow => funfair::pillow(&mut bench, paint),
        ObjectKind::Chest => funfair::chest(&mut bench, paint),
        ObjectKind::Stall => funfair::stall(&mut bench, paint),
        ObjectKind::Wheel => funfair::wheel(&mut bench, paint),
        ObjectKind::Carousel => funfair::carousel(&mut bench, paint),
        ObjectKind::Boot => funfair::boot(&mut bench, paint),
        ObjectKind::Umbrella => funfair::umbrella(&mut bench, paint),
        ObjectKind::Plank => funfair::plank(&mut bench, paint),
    }
    bench.parts
}

pub(crate) const CORNERS: [(f32, f32); 4] = [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)];

/// Numbers that look drawn at random, always the same for the same seed.
struct Draw(u64);

impl Draw {
    /// From 0 to 1. The generator of Numerical Recipes, by its high bits.
    fn share(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / (1_u32 << 24) as f32
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.share()
    }

    fn paint(&mut self) -> Paint {
        Paint::Red.next((self.share() * Paint::ALL.len() as f32) as usize)
    }

    /// Uneven parts of a whole, each about as long as asked.
    fn cut(&mut self, whole: f32, about: f32) -> Vec<f32> {
        let count = (whole / about).round().max(1.0) as usize;
        let parts: Vec<_> = (0..count).map(|_| self.between(0.6, 1.4)).collect();
        let sum: f32 = parts.iter().sum();
        parts.into_iter().map(|part| part / sum * whole).collect()
    }
}

/// What holds a road up.
pub fn pile(prop: &Prop) -> Vec<Part> {
    let mut draw = Draw(prop.seed);
    let mut bench = Workbench::new(
        prop.foot,
        Quat::from_rotation_y(prop.turn.to_radians()),
        1.0,
    );
    let about = match prop.kind {
        PropKind::Books => 1.3,
        PropKind::Cubes => 3.6,
        PropKind::Cartons => 9.0,
        PropKind::Games => 1.9,
    };
    let mut bottom = 0.0;
    for thick in draw.cut(prop.height, about) {
        let (paint, turn) = (draw.paint(), draw.between(-0.12, 0.12));
        match prop.kind {
            PropKind::Books => {
                let half = Vec2::new(draw.between(3.0, 4.1), draw.between(2.1, 2.7));
                book(&mut bench, paint, (bottom, thick), half, turn);
            }
            PropKind::Cubes => {
                let half = Vec3::new(1.8, thick / 2.0, 1.8);
                block(
                    &mut bench,
                    paint,
                    Vec3::Y * (bottom + thick / 2.0),
                    half,
                    2.0 * turn,
                );
            }
            PropKind::Cartons => {
                let half = Vec2::new(draw.between(4.0, 5.0), draw.between(2.6, 3.1));
                carton(&mut bench, paint, bottom, thick, half, turn);
            }
            PropKind::Games => {
                let half = Vec2::new(draw.between(4.2, 4.7), draw.between(2.6, 2.95));
                game(&mut bench, paint, (bottom, thick), half, turn);
            }
        }
        bottom += thick;
    }
    bench.parts
}

/// What a wall beside a road looks like, from the box that stops sounds. Nothing for plain ones.
pub fn facing(wall: &Solid, made_of: Masonry) -> Vec<Part> {
    let seed = wall.centre.x.to_bits() ^ wall.centre.z.to_bits().rotate_left(16);
    let mut draw = Draw(seed.into());
    let mut bench = Workbench::new(wall.centre - Vec3::Y * wall.half.y, wall.turn, 1.0);
    let (half, height) = (wall.half, 2.0 * wall.half.y);
    let mut row = |bench: &mut Workbench, depth: f32, bottom: f32, room: f32, shortest: f32| {
        let mut start = -half.z;
        for thick in draw.cut(2.0 * half.z, 0.9) {
            let tall = room * draw.between(shortest, 1.0);
            let deep = depth * draw.between(0.86, 1.0);
            let middle = Vec3::new(0.0, bottom + tall / 2.0, start + thick / 2.0);
            let cover = Stuff::Card(draw.paint());
            bench.cut(
                cover,
                middle,
                Vec3::new(deep, tall / 2.0, thick * 0.48),
                0.0,
            );
            let pages = Vec3::new(deep * 0.95, tall / 2.0 + 0.02, thick * 0.36);
            bench.cut(Stuff::Paper, middle, pages, 0.0);
            start += thick;
        }
    };
    match made_of {
        Masonry::Plaster => {}
        Masonry::Books => {
            let rows = (height / 8.0).round().max(1.0);
            let room = height / rows;
            for n in 0..rows as usize {
                let is_last = n + 1 == rows as usize;
                let shortest = if is_last { 0.78 } else { 1.0 };
                row(&mut bench, half.x, n as f32 * room, room - 0.05, shortest);
            }
        }
        Masonry::Shelf => {
            const BOARD: f32 = 0.35;
            const SIDE: f32 = 0.17;
            let floors = (height / 6.0).round().max(1.0);
            let room = (height - BOARD) / floors;
            for n in 0..=floors as usize {
                let middle = Vec3::new(0.0, n as f32 * room + BOARD / 2.0, -SIDE);
                let board = Vec3::new(half.x - 0.02, BOARD / 2.0, half.z - SIDE);
                bench.cut(Stuff::Varnish, middle, board, 0.0);
            }
            let back = Vec3::new(0.1, half.y - 0.02, half.z - SIDE - 0.02);
            bench.cut(Stuff::Varnish, Vec3::new(0.0, half.y, -SIDE), back, 0.0);
            let side = Vec3::new(half.x, half.y, SIDE);
            bench.cut(
                Stuff::Varnish,
                Vec3::new(0.0, half.y, half.z - SIDE),
                side,
                0.0,
            );
            // It was not emptied before the move.
            row(&mut bench, half.x * 0.8, BOARD, room - BOARD, 0.6);
        }
    }
    bench.parts
}

fn cube(bench: &mut Workbench, paint: Paint, bottom: f32, side: f32, turn: f32) {
    let middle = Vec3::Y * (bottom + side / 2.0);
    block(bench, paint, middle, Vec3::splat(side / 2.0), turn);
}

/// Painted, with a face of wood on each side.
fn block(bench: &mut Workbench, paint: Paint, middle: Vec3, half: Vec3, turn: f32) {
    bench.cut(Stuff::Lacquer(paint), middle, half * 0.98, turn);
    for out in Vec3::AXES {
        let face = half * (0.74 + out * 0.26);
        bench.cut(Stuff::Wood, middle, face, turn);
    }
}

/// A lid over a box, with a picture on each side.
fn game(bench: &mut Workbench, paint: Paint, (bottom, thick): (f32, f32), half: Vec2, turn: f32) {
    let around = Vec3::new(half.x, thick / 2.0, half.y);
    let middle = Vec3::Y * (bottom + thick / 2.0);
    bench.cut(
        Stuff::Paper,
        middle,
        around * Vec3::new(0.97, 1.0, 0.97),
        turn,
    );
    let lid = Vec3::Y * (bottom + thick * 0.58);
    let tall = Vec3::new(half.x, thick * 0.4, half.y);
    bench.cut(Stuff::Card(paint), lid, tall, turn);
    let picture = Vec3::new(half.x * 0.6, thick * 0.2, half.y + 0.03);
    bench.cut(Stuff::Card(paint.next(3)), lid, picture, turn);
    let picture = Vec3::new(half.x + 0.03, thick * 0.2, half.y * 0.5);
    bench.cut(Stuff::Card(Paint::Cream), lid, picture, turn);
}

/// Closed with tape, and with a label on a side.
fn carton(bench: &mut Workbench, paint: Paint, bottom: f32, height: f32, half: Vec2, turn: f32) {
    let middle = Vec3::Y * (bottom + height / 2.0);
    let around = Vec3::new(half.x, height / 2.0, half.y);
    let turned = Quat::from_rotation_y(turn);
    bench.cut(Stuff::Cardboard, middle, around * 0.985, turn);
    let tape = Vec3::new(around.x * 0.992, around.y, half.y * 0.1);
    bench.cut(Stuff::Tape, middle, tape, turn);
    let label = Vec3::new(half.x * 0.32, height * 0.13, half.y);
    let place = middle + turned * Vec3::new(half.x * 0.4, height * 0.16, 0.0);
    bench.cut(
        Stuff::Paper,
        place,
        label * Vec3::new(1.0, 1.0, 0.993),
        turn,
    );
    let stripe = Vec3::new(half.x * 0.32, height * 0.035, half.y);
    bench.cut(
        Stuff::Card(paint),
        place - Vec3::Y * height * 0.05,
        stripe,
        turn,
    );
}

/// A carton whose flaps are open, with something left in it.
fn opened(bench: &mut Workbench, paint: Paint) {
    const HALF: Vec2 = Vec2::new(0.56, 0.42);
    const BOARD: f32 = 0.012;
    const FLAP: f32 = 0.2;
    let height = 0.98;
    for side in [-1.0, 1.0] {
        let x = Vec3::new(side * HALF.x, height / 2.0, 0.0);
        let deep = Vec3::new(BOARD, height / 2.0, HALF.y - BOARD);
        bench.cut(Stuff::Cardboard, x, deep, 0.0);
        let z = Vec3::new(0.0, height / 2.0, side * HALF.y);
        let wide = Vec3::new(HALF.x - BOARD, height / 2.0, BOARD);
        bench.cut(Stuff::Cardboard, z, wide, 0.0); // They hang outside.
        let slope = 0.45;
        let out = FLAP * f32::cos(slope);
        let down = height - FLAP * f32::sin(slope);
        let flap = Quat::from_rotation_z(-side * slope);
        let middle = Vec3::new(side * (HALF.x + out), down, 0.0);
        bench.lean(
            Stuff::Cardboard,
            middle,
            Vec3::new(FLAP, BOARD, HALF.y),
            flap,
        );
        let flap = Quat::from_rotation_x(side * slope);
        let middle = Vec3::new(0.0, down, side * (HALF.y + out));
        bench.lean(
            Stuff::Cardboard,
            middle,
            Vec3::new(HALF.x, BOARD, FLAP),
            flap,
        );
    }
    let bottom = Vec3::new(HALF.x, 0.3, HALF.y);
    bench.cut(Stuff::Paper, Vec3::Y * 0.3, bottom * 0.97, 0.0);
    let things = [(-0.3, 0.86, 0.14), (0.02, 0.74, 0.12), (0.3, 0.92, 0.1)];
    for (i, (x, top, wide)) in things.into_iter().enumerate() {
        let half = Vec3::new(wide, top / 2.0, 0.3);
        bench.cut(
            Stuff::Card(paint.next(i * 2)),
            Vec3::new(x, top / 2.0, 0.0),
            half,
            0.0,
        );
    }
}

fn packet(bench: &mut Workbench, paint: Paint) {
    let half = Vec3::new(0.335, 0.5, 0.114);
    bench.cut(Stuff::Card(paint), Vec3::Y * 0.5, half, 0.0);
    let band = Vec3::new(0.338, 0.1, 0.117);
    bench.cut(Stuff::Card(Paint::Cream), Vec3::Y * 0.76, band, 0.0);
    let bowl = (
        Vec3::new(0.0, 0.36, -0.118),
        Quat::from_rotation_x(FRAC_PI_2),
    );
    bench.spin(
        Stuff::Card(paint.next(2)),
        24,
        bowl,
        [(0.2, 0.0), (0.2, 0.236)],
    );
}

fn frame(bench: &mut Workbench, paint: Paint) {
    let bar = 0.035;
    for side in [-1.0, 1.0] {
        let upright = Vec3::new(side * (0.4 - bar), 0.5, 0.0);
        bench.cut(Stuff::Varnish, upright, Vec3::new(bar, 0.5, 0.036), 0.0);
        let across = Vec3::new(0.0, 0.5 + side * (0.5 - bar), 0.0);
        bench.cut(
            Stuff::Varnish,
            across,
            Vec3::new(0.4 - 2.0 * bar, bar, 0.034),
            0.0,
        );
    }
    bench.cut(
        Stuff::Paper,
        Vec3::Y * 0.5,
        Vec3::new(0.38, 0.48, 0.02),
        0.0,
    );
    // A sea and the sun above it.
    let sea = Vec3::new(0.27, 0.13, 0.024);
    bench.cut(Stuff::Card(paint), Vec3::new(0.0, 0.3, 0.0), sea, 0.0);
    let sun = (
        Vec3::new(0.1, 0.62, -0.024),
        Quat::from_rotation_x(FRAC_PI_2),
    );
    bench.spin(
        Stuff::Card(paint.next(2)),
        24,
        sun,
        [(0.09, 0.0), (0.09, 0.048)],
    );
}

fn plant(bench: &mut Workbench, paint: Paint) {
    const LEAVES: u32 = 15;
    let glaze = Stuff::Ceramic(paint);
    bench.spin(glaze, ROUND, UPRIGHT, [(0.13, 0.0), (0.18, 0.24)]);
    bench.spin(glaze, ROUND, UPRIGHT, [(0.2, 0.22), (0.2, 0.28)]);
    bench.spin(Stuff::Tea, ROUND, UPRIGHT, [(0.17, 0.24), (0.17, 0.285)]);
    for n in 0..LEAVES {
        let share = n as f32 / LEAVES as f32;
        let around = Quat::from_rotation_y(n as f32 * 2.4);
        let (length, lean) = (0.7 - 0.28 * share, 0.05 + 0.72 * share);
        let turn = around * Quat::from_rotation_z(-lean);
        let middle = Vec3::Y * 0.27 + turn * Vec3::Y * length / 2.0;
        bench.lean(
            Stuff::Leaf,
            middle,
            Vec3::new(0.006, length / 2.0, 0.045),
            turn,
        );
    }
}

/// Its back is towards -Z.
fn sofa(bench: &mut Workbench, paint: Paint) {
    let cloth = Stuff::Thread(paint);
    for (x, z) in CORNERS {
        let foot = Vec3::new(x * 1.15, 0.05, z * 0.44);
        bench.cut(Stuff::Varnish, foot, Vec3::new(0.05, 0.05, 0.05), 0.0);
    }
    bench.cut(cloth, Vec3::Y * 0.22, Vec3::new(1.25, 0.12, 0.54), 0.0);
    bench.cut(
        cloth,
        Vec3::new(0.0, 0.6, -0.44),
        Vec3::new(1.24, 0.4, 0.12),
        0.0,
    );
    for side in [-1.0, 1.0] {
        let arm = Vec3::new(side * 1.17, 0.4, 0.0);
        bench.cut(cloth, arm, Vec3::new(0.13, 0.305, 0.55), 0.0);
        let seat = Vec3::new(side * 0.51, 0.41, 0.12);
        bench.cut(cloth, seat, Vec3::new(0.5, 0.08, 0.43), 0.0);
        let back = Vec3::new(side * 0.51, 0.7, -0.26);
        bench.lean(
            cloth,
            back,
            Vec3::new(0.48, 0.22, 0.08),
            Quat::from_rotation_x(-0.18),
        );
    }
}

/// Open towards +Z.
fn shelf(bench: &mut Workbench, paint: Paint) {
    const FLOORS: usize = 6;
    const BOARD: f32 = 0.006;
    let mut draw = Draw(paint as u64 + 11);
    for side in [-1.0, 1.0] {
        let upright = Vec3::new(side * (0.22 - BOARD), 0.5, 0.0);
        bench.cut(Stuff::Varnish, upright, Vec3::new(BOARD, 0.5, 0.085), 0.0);
    }
    let back = Vec3::new(0.0, 0.5, -0.08);
    bench.cut(Stuff::Varnish, back, Vec3::new(0.21, 0.498, 0.004), 0.0);
    let room = (1.0 - 2.0 * BOARD) / FLOORS as f32;
    for n in 0..=FLOORS {
        let board = Vec3::Y * (BOARD + n as f32 * room);
        bench.cut(Stuff::Varnish, board, Vec3::new(0.209, BOARD, 0.083), 0.0);
        if n == FLOORS {
            break;
        }
        let mut x = -0.2;
        let end = x + draw.between(0.1, 0.38);
        while x < end {
            let (thick, tall) = (draw.between(0.012, 0.024), draw.between(0.09, 0.135));
            let middle = Vec3::new(x + thick / 2.0, board.y + BOARD + tall / 2.0, -0.01);
            let half = Vec3::new(thick * 0.46, tall / 2.0, 0.055);
            bench.cut(Stuff::Card(draw.paint()), middle, half, 0.0);
            x += thick;
        }
    }
}
/// Lies on its side, with its back towards +X.
fn book(bench: &mut Workbench, paint: Paint, (bottom, thick): (f32, f32), size: Vec2, turn: f32) {
    let cover = Stuff::Card(paint);
    let board = 0.08 * thick;
    let turned = Quat::from_rotation_y(turn);
    for middle in [bottom + board, bottom + thick - board] {
        let half = Vec3::new(size.x, board, size.y);
        bench.cut(cover, Vec3::Y * middle, half, turn);
    }
    let middle = bottom + thick / 2.0;
    let back = turned * Vec3::X * (size.x - board) + Vec3::Y * middle;
    bench.cut(
        cover,
        back,
        Vec3::new(board, thick / 2.0 - 2.0 * board, size.y),
        turn,
    );
    let pages = Vec3::new(size.x * 0.95, thick / 2.0 - 2.0 * board, size.y * 0.95);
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
        let bar = Vec3::new(0.14, 0.035, 0.066);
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
    for (x, y) in CORNERS {
        let hole = through(x * 0.12, y * 0.12, 0.2);
        bench.spin(Stuff::Tea, 10, hole, [(0.065, 0.0), (0.065, 0.2)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(kind: ObjectKind, turn: f32) -> Object {
        Object {
            kind,
            paint: Paint::Red,
            pose: Pose::Standing,
            at: Vec2::new(30.0, -20.0),
            turn,
            size: 7.0,
            base: -3.0,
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
        for (kind, pose) in ObjectKind::ALL
            .into_iter()
            .flat_map(|kind| [Pose::Standing, Pose::Lying].map(|pose| (kind, pose)))
        {
            for turn in [0.0, 77.0] {
                let object = Object {
                    pose,
                    ..object(kind, turn)
                };
                let points: Vec<_> = parts(&object).iter().flat_map(corners).collect();
                let away = |at: &Vec3| Vec2::new(at.x, at.z).distance(object.at);
                let radius = points.iter().map(away).fold(0.0, f32::max);
                let share = radius / object.radius();
                assert!((0.6..=1.01).contains(&share), "{kind:?} {pose:?}: {share}");
                let heights = || points.iter().map(|at| at.y);
                let low = heights().fold(f32::MAX, f32::min) - object.base;
                let high = heights().fold(f32::MIN, f32::max) - object.top();
                let slack = 0.12 * (object.top() - object.base);
                assert!((-0.02..slack).contains(&low), "{kind:?} {pose:?}: {low}");
                assert!((-slack..0.02).contains(&high), "{kind:?} {pose:?}: {high}");
            }
        }
    }

    #[test]
    fn a_pile_reaches_the_road_and_stays_in_its_place() {
        for kind in PropKind::ALL {
            for (seed, height) in [(1, 0.5), (2, 7.0), (3, 30.0)] {
                let prop = Prop {
                    kind,
                    foot: Vec3::new(5.0, -7.0, 9.0),
                    height,
                    turn: 0.0,
                    half: Vec2::new(5.4, 3.6),
                    seed,
                };
                let points: Vec<_> = pile(&prop).iter().flat_map(corners).collect();
                let top = points.iter().map(|at| at.y).fold(f32::MIN, f32::max);
                assert!(
                    (top - prop.foot.y - height).abs() < 0.05 * height,
                    "{kind:?} {top}"
                );
                for at in points {
                    let from = (at - prop.foot).abs();
                    assert!(
                        from.x < prop.half.x && from.z < prop.half.y,
                        "{kind:?} {from}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_facing_of_a_wall_follows_it() {
        let wall = Solid {
            centre: Vec3::new(3.0, 4.0, 5.0),
            half: Vec3::new(1.5, 7.5, 2.0),
            turn: Quat::from_rotation_y(0.4),
        };
        assert!(facing(&wall, Masonry::Plaster).is_empty());
        for made_of in [Masonry::Books, Masonry::Shelf] {
            let parts = facing(&wall, made_of);
            assert!(parts.len() > 6);
            for at in parts.iter().flat_map(corners) {
                let own = (wall.turn.inverse() * (at - wall.centre)).abs();
                assert!((own - wall.half).max_element() < 0.03, "{made_of:?} {own}");
            }
        }
    }

    struct Face {
        middle: Vec3,
        normal: Vec3,
        sides: [Vec3; 2],
        is_round: bool,
    }

    impl Face {
        fn all(part: &Part) -> Vec<Self> {
            match part.form {
                Form::Straight(solid) => (0..6)
                    .map(|n| {
                        let axis = |n: usize| solid.turn * Vec3::AXES[n % 3];
                        let normal = axis(n) * if n < 3 { 1.0 } else { -1.0 };
                        Self {
                            middle: solid.centre + normal * solid.half[n % 3],
                            normal,
                            sides: [1, 2].map(|k| axis(n + k) * solid.half[(n + k) % 3]),
                            is_round: false,
                        }
                    })
                    .collect(),
                Form::Turned(part) => [(part.outline[0], -1.0), (part.outline[1], 1.0)]
                    .map(|(end, up)| Self {
                        middle: part.foot + part.turn * Vec3::Y * end.y,
                        normal: part.turn * Vec3::Y * up,
                        sides: [Vec3::X, Vec3::Z].map(|side| part.turn * side * end.x),
                        is_round: true,
                    })
                    .into(),
            }
        }

        fn points(&self) -> impl Iterator<Item = Vec3> {
            let at = |n: i32| [n % 11, n / 11].map(|k| (k as f32 - 5.0) / 5.5);
            let is_on = move |[x, y]: &[f32; 2]| !self.is_round || x.hypot(*y) < 0.95;
            (0..121)
                .map(at)
                .filter(is_on)
                .map(|[x, y]| self.middle + self.sides[0] * x + self.sides[1] * y)
        }

        /// Its edges are left out.
        fn holds(&self, at: Vec3) -> bool {
            let from = at - self.middle;
            let [x, y] = self.sides.map(|side| {
                let length = side.length().max(1e-6);
                from.dot(side / length).abs() / (length - 0.02).max(1e-6)
            });
            from.dot(self.normal).abs() < 0.003
                && if self.is_round {
                    x.hypot(y) < 1.0
                } else {
                    x < 1.0 && y < 1.0
                }
        }
    }

    /// Around a part.
    fn ball(part: &Part) -> (Vec3, f32) {
        match part.form {
            Form::Straight(solid) => (solid.centre, solid.half.length()),
            Form::Turned(part) => {
                let [bottom, top] = part.outline;
                (part.foot, bottom.length().max(top.length()))
            }
        }
    }

    fn is_inside(part: &Part, at: Vec3) -> bool {
        match part.form {
            Form::Straight(solid) => {
                let own = solid.turn.inverse() * (at - solid.centre);
                (solid.half - own.abs()).min_element() > 1e-3
            }
            Form::Turned(part) => {
                let own = part.turn.inverse() * (at - part.foot);
                let [bottom, top] = part.outline;
                let share = (own.y - bottom.y) / (top.y - bottom.y);
                (0.0..1.0).contains(&share)
                    && own.x.hypot(own.z) < 0.97 * bottom.lerp(top, share).x - 1e-3
            }
        }
    }

    /// Two faces of a thing in the same place would flicker.
    fn check_planes(name: &str, parts: &[Part]) {
        let faces: Vec<_> = parts.iter().map(Face::all).collect();
        let balls: Vec<_> = parts.iter().map(ball).collect();
        for (one, other) in (0..parts.len()).flat_map(|n| (0..parts.len()).map(move |m| (n, m))) {
            let [(here, near), (there, far)] = [balls[one], balls[other]];
            if here.distance(there) > near + far {
                continue;
            }
            for (a, b) in faces[one]
                .iter()
                .flat_map(|a| faces[other].iter().map(move |b| (a, b)))
            {
                // Nobody sees what is below.
                if one == other || a.normal.dot(b.normal) < 0.9995 || a.normal.y < -0.99 {
                    continue;
                }
                let is_seen = |at: Vec3| {
                    let before = at + a.normal * 0.01;
                    b.holds(at) && !parts.iter().any(|part| is_inside(part, before))
                };
                let shared = a.points().find(|at| is_seen(*at));
                let stuffs = [parts[one].stuff, parts[other].stuff];
                assert_eq!(shared, None, "{name}: {stuffs:?}");
            }
        }
    }

    #[test]
    fn no_two_faces_share_a_place() {
        for kind in ObjectKind::ALL {
            let size = *kind.sizes().start();
            check_planes(
                &format!("{kind:?}"),
                &parts(&Object {
                    size,
                    ..object(kind, 0.0)
                }),
            );
        }
        for kind in PropKind::ALL {
            let prop = Prop {
                kind,
                foot: Vec3::ZERO,
                height: 7.0,
                turn: 0.0,
                half: Vec2::new(5.4, 3.6),
                seed: 4,
            };
            check_planes(&format!("pile of {kind:?}"), &pile(&prop));
        }
        let wall = Solid {
            centre: Vec3::ZERO,
            half: Vec3::new(1.5, 8.5, 2.0),
            turn: Quat::IDENTITY,
        };
        for made_of in [Masonry::Books, Masonry::Shelf] {
            check_planes(&format!("wall of {made_of:?}"), &facing(&wall, made_of));
        }
        let house = track::Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        check_planes("room", &crate::fittings(&house));
        let stairs = track::Track::parse(include_str!("../../../tracks/stairs.toml")).unwrap();
        check_planes("storeys", &crate::storeys(&stairs));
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
