//! The bedroom and the funfair that a child built there.

use std::f32::consts::{FRAC_PI_2, TAU};

use glam::{Quat, Vec3};
use track::Paint;

use crate::objects::{CORNERS, ROUND, Stuff, UPRIGHT, Workbench};

/// Its back is towards -Z.
pub(crate) fn desk(bench: &mut Workbench, paint: Paint) {
    let wood = Stuff::Varnish;
    bench.cut(wood, Vec3::Y * 0.975, Vec3::new(1.1, 0.025, 0.52), 0.0);
    bench.cut(
        wood,
        Vec3::new(0.0, 0.62, -0.455),
        Vec3::new(1.03, 0.3, 0.018),
        0.0,
    );
    for z in [-0.44, 0.44] {
        let leg = Vec3::new(-1.0, 0.475, z);
        bench.cut(wood, leg, Vec3::new(0.05, 0.475, 0.05), 0.0);
    }
    bench.cut(
        wood,
        Vec3::new(0.76, 0.475, 0.0),
        Vec3::new(0.29, 0.475, 0.48),
        0.0,
    );
    for (n, height) in [0.78, 0.5, 0.2].into_iter().enumerate() {
        let front = Vec3::new(0.76, height, 0.485);
        bench.cut(
            Stuff::Lacquer(paint.next(n * 2)),
            front,
            Vec3::new(0.25, 0.115, 0.02),
            0.0,
        );
        let knob = (front + Vec3::Z * 0.02, Quat::from_rotation_x(FRAC_PI_2));
        bench.spin(Stuff::Brass, 12, knob, [(0.025, 0.0), (0.02, 0.015)]);
    }
}

/// One sits on it looking towards +Z.
pub(crate) fn chair(bench: &mut Workbench, paint: Paint) {
    let wood = Stuff::Lacquer(paint);
    bench.cut(wood, Vec3::Y * 0.5, Vec3::new(0.24, 0.02, 0.24), 0.0);
    for x in [-0.21, 0.21] {
        bench.cut(
            wood,
            Vec3::new(x, 0.24, 0.2),
            Vec3::new(0.022, 0.24, 0.022),
            0.0,
        );
        bench.cut(
            wood,
            Vec3::new(x, 0.5, -0.215),
            Vec3::new(0.022, 0.5, 0.024),
            0.0,
        );
        bench.cut(
            Stuff::Wood,
            Vec3::new(x, 0.2, 0.0),
            Vec3::new(0.012, 0.015, 0.2),
            0.0,
        );
    }
    for height in [0.66, 0.79, 0.92] {
        let slat = Vec3::new(0.19, 0.04, 0.012);
        bench.cut(Stuff::Wood, Vec3::new(0.0, height, -0.215), slat, 0.0);
    }
}

/// The head is towards -Z.
pub(crate) fn bed(bench: &mut Workbench, paint: Paint) {
    let (wood, quilt) = (Stuff::Varnish, Stuff::Thread(paint));
    bench.cut(
        wood,
        Vec3::new(0.0, 0.5, -1.17),
        Vec3::new(0.58, 0.5, 0.03),
        0.0,
    );
    bench.cut(
        wood,
        Vec3::new(0.0, 0.34, 1.17),
        Vec3::new(0.58, 0.34, 0.03),
        0.0,
    );
    bench.cut(wood, Vec3::Y * 0.3, Vec3::new(0.56, 0.07, 1.15), 0.0);
    let sheet = Stuff::Thread(Paint::Cream);
    bench.cut(sheet, Vec3::Y * 0.46, Vec3::new(0.53, 0.1, 1.13), 0.0);
    bench.cut(
        quilt,
        Vec3::new(0.0, 0.46, 0.3),
        Vec3::new(0.575, 0.13, 0.82),
        0.0,
    );
    // Its top is folded back.
    bench.cut(
        sheet,
        Vec3::new(0.0, 0.47, -0.46),
        Vec3::new(0.572, 0.135, 0.09),
        0.0,
    );
    let pillow = Vec3::new(0.03, 0.61, -0.86);
    bench.lean(
        sheet,
        pillow,
        Vec3::new(0.36, 0.055, 0.2),
        Quat::from_rotation_x(0.12),
    );
}

/// Opens towards +Z.
pub(crate) fn wardrobe(bench: &mut Workbench, paint: Paint) {
    let wood = Stuff::Varnish;
    bench.cut(wood, Vec3::Y * 0.51, Vec3::new(0.34, 0.46, 0.15), 0.0);
    bench.cut(wood, Vec3::Y * 0.98, Vec3::new(0.36, 0.02, 0.17), 0.0);
    for (x, z) in CORNERS {
        let foot = Vec3::new(x * 0.31, 0.025, z * 0.12);
        bench.cut(wood, foot, Vec3::new(0.02, 0.025, 0.02), 0.0);
    }
    for side in [-1.0, 1.0] {
        let door = Vec3::new(side * 0.168, 0.55, 0.153);
        bench.cut(wood, door, Vec3::new(0.16, 0.38, 0.006), 0.0);
        for (height, half) in [(0.73, 0.16), (0.36, 0.15)] {
            let panel = Vec3::new(side * 0.168, height, 0.156);
            let half = Vec3::new(0.115, half, 0.006);
            bench.cut(Stuff::Lacquer(paint), panel, half, 0.0);
        }
        let knob = (
            Vec3::new(side * 0.022, 0.54, 0.158),
            Quat::from_rotation_x(FRAC_PI_2),
        );
        bench.spin(Stuff::Brass, 12, knob, [(0.008, 0.0), (0.006, 0.01)]);
    }
    bench.cut(
        wood,
        Vec3::new(0.0, 0.11, 0.153),
        Vec3::new(0.32, 0.04, 0.006),
        0.0,
    );
}

/// Soft, so its sides are thinner than its middle.
pub(crate) fn pillow(bench: &mut Workbench, paint: Paint) {
    for (x, y, z) in [
        (1.8, 0.5, 1.1),
        (2.0, 0.42, 1.3),
        (2.15, 0.3, 1.45),
        (2.3, 0.13, 1.6),
    ] {
        bench.cut(Stuff::Thread(paint), Vec3::Y * 0.5, Vec3::new(x, y, z), 0.0);
    }
}

pub(crate) fn chest(bench: &mut Workbench, paint: Paint) {
    let wood = Stuff::Lacquer(paint);
    bench.cut(wood, Vec3::Y * 0.4, Vec3::new(0.9, 0.4, 0.45), 0.0);
    bench.cut(Stuff::Wood, Vec3::Y * 0.9, Vec3::new(0.95, 0.1, 0.5), 0.0);
    for x in [-0.6, 0.6] {
        let strap = Vec3::new(0.05, 0.395, 0.46);
        bench.cut(Stuff::Brass, Vec3::new(x, 0.4, 0.0), strap, 0.0);
    }
    bench.cut(
        Stuff::Brass,
        Vec3::new(0.0, 0.78, 0.46),
        Vec3::new(0.1, 0.13, 0.05),
        0.0,
    );
    bench.cut(
        Stuff::Card(paint.next(2)),
        Vec3::new(0.0, 0.36, 0.0),
        Vec3::new(0.3, 0.2, 0.455),
        0.0,
    );
}

/// Sells towards +Z, under a striped cloth.
pub(crate) fn stall(bench: &mut Workbench, paint: Paint) {
    const STRIPES: usize = 6;
    bench.cut(
        Stuff::Wood,
        Vec3::new(0.0, 0.17, 0.12),
        Vec3::new(0.42, 0.17, 0.14),
        0.0,
    );
    bench.cut(
        Stuff::Card(paint),
        Vec3::new(0.0, 0.17, 0.13),
        Vec3::new(0.36, 0.12, 0.14),
        0.0,
    );
    bench.cut(
        Stuff::Wood,
        Vec3::new(0.0, 0.36, 0.12),
        Vec3::new(0.45, 0.02, 0.18),
        0.0,
    );
    bench.cut(
        Stuff::Card(paint.next(3)),
        Vec3::new(0.0, 0.42, -0.3),
        Vec3::new(0.42, 0.42, 0.01),
        0.0,
    );
    for (x, z) in CORNERS {
        let post = (Vec3::new(x * 0.43, 0.0, z * 0.3), Quat::IDENTITY);
        bench.spin(
            Stuff::Lacquer(Paint::Cream),
            8,
            post,
            [(0.018, 0.0), (0.018, 0.86)],
        );
    }
    let wide = 1.0 / STRIPES as f32;
    for n in 0..STRIPES {
        let cloth = Stuff::Thread(if n % 2 == 0 { paint } else { Paint::Cream });
        let x = (n as f32 + 0.5) * wide - 0.5;
        // Two slopes from the ridge, then what hangs in front.
        for side in [-1.0, 1.0] {
            let slope = Vec3::new(x, 0.9, side * 0.185);
            let half = Vec3::new(wide / 2.0, 0.008, 0.2);
            bench.lean(cloth, slope, half, Quat::from_rotation_x(side * 0.42));
        }
        let drop = 0.05 + 0.02 * (n % 2) as f32;
        let hung = Vec3::new(x, 0.82 - drop, 0.368);
        bench.cut(cloth, hung, Vec3::new(wide / 2.0 - 0.002, drop, 0.006), 0.0);
    }
    for (n, x) in [-0.28, -0.05, 0.2].into_iter().enumerate() {
        let prize = Vec3::new(x, 0.44, 0.1 + 0.04 * n as f32);
        bench.cut(
            Stuff::Lacquer(paint.next(n + 1)),
            prize,
            Vec3::splat(0.055),
            n as f32 * 0.4,
        );
    }
}

/// Seen from +Z and -Z.
pub(crate) fn wheel(bench: &mut Workbench, paint: Paint) {
    const CABINS: usize = 10;
    const REACH: f32 = 0.42;
    let hub = Vec3::Y * 0.52;
    let around = |n: f32| Quat::from_rotation_z(n / CABINS as f32 * TAU);
    for side in [-1.0, 1.0] {
        let depth = Vec3::Z * side * 0.07;
        for n in 0..2 * CABINS {
            let turn = around(n as f32 / 2.0);
            let rim = Vec3::new(REACH * 0.158, 0.009, 0.007 + 0.002 * (n % 2) as f32);
            bench.lean(
                Stuff::Lacquer(paint),
                hub + turn * Vec3::Y * REACH + depth,
                rim,
                turn,
            );
        }
        for n in 0..CABINS {
            let turn = around(n as f32);
            let spoke = Vec3::new(0.006, REACH / 2.0, 0.004 + 0.00025 * n as f32);
            let middle = hub + turn * Vec3::Y * REACH / 2.0 + depth;
            bench.lean(Stuff::Wood, middle, spoke, turn);
        }
        for x in [-1.0, 1.0] {
            let leg = Quat::from_rotation_z(x * 0.42);
            let foot = Vec3::new(0.012, 0.279, 0.012 + 0.002 * x);
            let middle = hub + Vec3::new(x * 0.115, -0.26, side * 0.125);
            bench.lean(Stuff::Varnish, middle, foot, leg);
        }
    }
    let axle = (hub - Vec3::Z * 0.15, Quat::from_rotation_x(FRAC_PI_2));
    bench.spin(Stuff::Brass, 14, axle, [(0.03, 0.0), (0.03, 0.3)]);
    for n in 0..CABINS {
        let hung = hub + around(n as f32) * Vec3::Y * REACH - Vec3::Y * 0.035;
        let color = Stuff::Card(paint.next(n + 1));
        bench.cut(
            color,
            hung - Vec3::Y * 0.015,
            Vec3::new(0.035, 0.022, 0.055),
            0.0,
        );
        bench.cut(
            Stuff::Card(Paint::Cream),
            hung + Vec3::Y * 0.03,
            Vec3::new(0.038, 0.006, 0.058),
            0.0,
        );
    }
}

pub(crate) fn carousel(bench: &mut Workbench, paint: Paint) {
    const HORSES: usize = 8;
    let cream = Stuff::Lacquer(Paint::Cream);
    bench.spin(Stuff::Wood, ROUND, UPRIGHT, [(0.45, 0.0), (0.45, 0.04)]);
    bench.spin(
        Stuff::Lacquer(paint),
        ROUND,
        UPRIGHT,
        [(0.42, 0.04), (0.42, 0.08)],
    );
    bench.spin(
        Stuff::Card(paint.next(5)),
        12,
        UPRIGHT,
        [(0.1, 0.08), (0.1, 0.66)],
    );
    bench.spin(cream, ROUND, UPRIGHT, [(0.45, 0.62), (0.46, 0.7)]);
    bench.spin(
        Stuff::Thread(paint),
        ROUND,
        UPRIGHT,
        [(0.44, 0.7), (0.16, 0.86)],
    );
    bench.spin(cream, ROUND, UPRIGHT, [(0.16, 0.86), (0.02, 0.95)]);
    bench.spin(Stuff::Brass, 10, UPRIGHT, [(0.03, 0.94), (0.0, 1.0)]);
    for n in 0..HORSES {
        let turn = Quat::from_rotation_y(n as f32 / HORSES as f32 * TAU);
        let at = turn * Vec3::X * 0.31;
        let height = 0.26 + 0.07 * (n as f32 * 2.2).sin();
        bench.spin(
            Stuff::Brass,
            6,
            (at, Quat::IDENTITY),
            [(0.008, 0.08), (0.008, 0.62)],
        );
        let coat = Stuff::Lacquer(paint.next(1 + n * 3));
        let mut limb = |x: f32, y: f32, z: f32, half: Vec3| {
            bench.lean(coat, at + turn * Vec3::new(x, height + y, z), half, turn);
        };
        limb(0.0, 0.0, 0.0, Vec3::new(0.022, 0.03, 0.065));
        limb(0.0, 0.055, 0.06, Vec3::new(0.016, 0.045, 0.02));
        limb(0.0, 0.085, 0.085, Vec3::new(0.014, 0.017, 0.03));
        for z in [-0.045, 0.045] {
            limb(0.0, -0.06, z, Vec3::new(0.018, 0.035, 0.009));
        }
    }
}

/// Of rubber, with its toe towards +Z.
pub(crate) fn boot(bench: &mut Workbench, paint: Paint) {
    let rubber = Stuff::Ceramic(paint);
    let leg = (Vec3::new(0.0, 0.0, -0.17), Quat::IDENTITY);
    bench.spin(rubber, 18, leg, [(0.15, 0.06), (0.14, 0.4)]);
    bench.spin(rubber, 18, leg, [(0.14, 0.4), (0.18, 0.94)]);
    bench.spin(
        Stuff::Ceramic(Paint::Cream),
        18,
        leg,
        [(0.19, 0.92), (0.19, 0.992)],
    );
    bench.spin(Stuff::Tea, 18, leg, [(0.165, 0.95), (0.165, 1.0)]);
    let toe = (Vec3::new(0.0, 0.0, 0.17), Quat::IDENTITY);
    bench.spin(rubber, 18, toe, [(0.155, 0.06), (0.12, 0.27)]);
    bench.cut(
        rubber,
        Vec3::new(0.0, 0.17, 0.0),
        Vec3::new(0.135, 0.11, 0.17),
        0.0,
    );
    bench.cut(
        Stuff::Tea,
        Vec3::new(0.0, 0.03, 0.0),
        Vec3::new(0.165, 0.03, 0.335),
        0.0,
    );
}

/// Closed, on its point.
pub(crate) fn umbrella(bench: &mut Workbench, paint: Paint) {
    let cloth = Stuff::Thread(paint);
    bench.spin(Stuff::Brass, 8, UPRIGHT, [(0.004, 0.0), (0.008, 0.08)]);
    bench.spin(cloth, 12, UPRIGHT, [(0.012, 0.07), (0.05, 0.6)]);
    bench.spin(cloth, 12, UPRIGHT, [(0.05, 0.6), (0.022, 0.72)]);
    bench.spin(
        Stuff::Thread(paint.next(3)),
        12,
        UPRIGHT,
        [(0.052, 0.5), (0.053, 0.54)],
    );
    bench.spin(Stuff::Varnish, 10, UPRIGHT, [(0.01, 0.7), (0.01, 0.97)]);
    let handle = Vec3::new(0.028, 0.985, 0.0);
    bench.cut(Stuff::Varnish, handle, Vec3::new(0.042, 0.015, 0.012), 0.0);
    bench.cut(
        Stuff::Varnish,
        Vec3::new(0.057, 0.94, 0.0),
        Vec3::new(0.012, 0.035, 0.011),
        0.0,
    );
}

pub(crate) fn plank(bench: &mut Workbench, paint: Paint) {
    bench.cut(Stuff::Wood, Vec3::Y * 0.5, Vec3::new(0.12, 0.5, 0.02), 0.0);
    for height in [0.06, 0.94] {
        let band = Vec3::new(0.122, 0.02, 0.022);
        bench.cut(Stuff::Lacquer(paint), Vec3::Y * height, band, 0.0);
    }
}
