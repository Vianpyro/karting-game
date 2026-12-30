//! The landings, the stairs and the banisters of a house.

use glam::{Quat, Vec2, Vec3};
use track::{FLOOR, RoomSide, Storey, Track};

use crate::objects::{Part, Stuff, Workbench};

const WHITE: Stuff = Stuff::Lacquer(track::Paint::Cream);
/// Of the boards one walks on.
const BOARD: f32 = 0.5;
/// What a board goes beyond the one below it.
const NOSE: f32 = 0.35;
/// Of a banister, a little less than one metre in a house.
const TALL: f32 = 27.0;
/// From the side of the storey to its banister.
const INSET: f32 = 1.4;
/// Between two of its bars, about.
const APART: f32 = 4.4;

pub fn storeys(track: &Track) -> Vec<Part> {
    let mut bench = Workbench::new(Vec3::ZERO, Quat::IDENTITY, 1.0);
    for storey in track.storeys() {
        boards(&mut bench, storey);
        for side in &storey.rails {
            banister(&mut bench, storey, *side);
        }
    }
    bench.parts
}

fn boards(bench: &mut Workbench, storey: &Storey) {
    /// Of the bare wood on each side of the carpet.
    const BARE: f32 = 6.0;
    let down = storey.stairs.map(|stairs| -stairs.down.inwards());
    for tread in storey.treads() {
        let (middle, half) = ((tread.from + tread.to) / 2.0, (tread.to - tread.from) / 2.0);
        let mut lay = |stuff: Stuff, [low, high]: [f32; 2], at: Vec2, half: Vec2| {
            let middle = Vec3::new(at.x, f32::midpoint(low, high), at.y);
            let half = Vec3::new(half.x, (high - low) / 2.0, half.y);
            bench.cut(stuff, middle, half, 0.0);
        };
        let top = tread.top;
        lay(WHITE, [FLOOR, top - BOARD], middle, half);
        let nose = down.unwrap_or_default() * NOSE / 2.0;
        lay(
            Stuff::Varnish,
            [top - BOARD, top],
            middle + nose,
            half + nose.abs(),
        );
        let carpet = Stuff::Thread(storey.paint);
        if let Some(down) = down {
            let cover = half + nose.abs() - down.perp().abs() * BARE;
            // It also hangs over the nose, down to the next board.
            let at = middle + nose + down * 0.06;
            lay(carpet, [top - BOARD - 0.08, top + 0.07], at, cover);
        } else if half.min_element() > 2.0 * BARE {
            lay(carpet, [top, top + 0.07], middle, half - BARE / 2.0);
        }
    }
}

fn banister(bench: &mut Workbench, storey: &Storey, side: RoomSide) {
    let (from, to) = (Vec2::from(storey.from), Vec2::from(storey.to));
    let inwards = side.inwards();
    let along = inwards.perp().abs();
    let line = Vec2::select(inwards.cmpgt(Vec2::ZERO), from, to) + inwards * INSET;
    // Its two ends, keeping the place across.
    let ends = [from, to].map(|end| end * along + line * inwards.abs());
    let high = FLOOR + storey.height;
    let heights = match storey.stairs {
        Some(stairs) if stairs.down.inwards().dot(along).abs() > 0.5 => {
            let low = FLOOR + stairs.to;
            if stairs.down.inwards().dot(along) < 0.0 {
                [high, low]
            } else {
                [low, high]
            }
        }
        _ => [high; 2],
    };
    let long = ends[0].distance(ends[1]);
    let count = (long / APART).round().max(1.0) as usize;
    let feet: Vec<_> = storey.treads().collect();
    let place = |share: f32| {
        let at = ends[0].lerp(ends[1], share);
        let line = heights[0] + (heights[1] - heights[0]) * share;
        Vec3::new(at.x, line, at.y)
    };
    for n in 0..count {
        let at = place((n as f32 + 0.5) / count as f32);
        let holds = |tread: &&track::Tread| {
            let at = Vec2::new(at.x, at.z);
            at.cmpge(tread.from).all() && at.cmple(tread.to).all()
        };
        let foot = feet.iter().find(holds).map_or(at.y, |tread| tread.top);
        let tall = at.y + TALL - foot;
        let up = (at.with_y(foot), Quat::IDENTITY);
        bench.spin(WHITE, 8, up, [(0.75, 0.0), (0.45, 0.22 * tall)]);
        bench.spin(WHITE, 8, up, [(0.45, 0.22 * tall), (0.45, tall)]);
    }
    let [start, end] = [0.0, 1.0].map(place);
    let slope = Quat::from_rotation_arc(Vec3::Z, (end - start).normalize_or(Vec3::Z));
    let middle = (start + end) / 2.0 + Vec3::Y * TALL;
    let half = Vec3::new(1.1, 0.6, start.distance(end) / 2.0 - 0.5);
    bench.lean(Stuff::Varnish, middle, half, slope);
    for end in [start, end] {
        let inside = (middle - end).with_y(0.0).normalize_or(Vec3::Z) * 1.6;
        let foot = end + inside;
        let half = Vec3::new(1.3, TALL / 2.0 + 1.5, 1.3);
        bench.cut(Stuff::Varnish, foot + Vec3::Y * half.y, half, 0.0);
        let knob = (foot + Vec3::Y * (2.0 * half.y), Quat::IDENTITY);
        bench.spin(Stuff::Varnish, 14, knob, [(0.9, 0.0), (1.7, 1.4)]);
        bench.spin(Stuff::Varnish, 14, knob, [(1.7, 1.4), (0.7, 3.0)]);
    }
}
