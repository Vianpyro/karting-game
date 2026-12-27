//! Noises that repeat without a seam. `at` goes from 0 to 1 across the tile.

use bevy::math::{IVec2, Vec2, Vec4, Vec4Swizzles};

/// The same numbers on every computer.
fn hash(cell: IVec2, seed: u32) -> u32 {
    let mut h = seed
        .wrapping_mul(0x9e37_79b9)
        .wrapping_add((cell.x as u32).wrapping_mul(0x85eb_ca6b))
        .wrapping_add((cell.y as u32).wrapping_mul(0xc2b2_ae35));
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

/// From 0 to 1.
fn share(hash: u32) -> f32 {
    (hash & 0xffff) as f32 / 65535.0
}

/// Rounds down. The usual way calls a function on processors without SSE 4.1, the least that the
/// game asks for.
fn below(at: Vec2) -> IVec2 {
    let near = at.as_ivec2();
    near - IVec2::from(near.as_vec2().cmpgt(at))
}

/// Most cells are in the tile already, and dividing is slow.
fn wrap(cell: IVec2, period: IVec2) -> IVec2 {
    if cell.cmpge(IVec2::ZERO).all() && cell.cmplt(period).all() {
        cell
    } else {
        cell.rem_euclid(period)
    }
}

/// From about -1 to 1, 0 on the lattice.
fn gradient(at: Vec2, period: IVec2, seed: u32) -> f32 {
    let at = at * period.as_vec2();
    let cell = below(at);
    let part = at - cell.as_vec2();
    let near = wrap(cell, period);
    let far = wrap(near + 1, period);
    // The corners, two in each row. Together they take one division where each would take its own.
    let hashes = [near.y, far.y].map(|y| [near.x, far.x].map(|x| hash(IVec2::new(x, y), seed)));
    let [[a, b], [c, d]] = hashes;
    // An angle would take a sine for each corner, and most of the time to start.
    let slopes = |shift: u32| {
        let low = [a, b, c, d].map(|h| (h >> shift & 0xffff) as i32 as f32);
        Vec4::from_array(low) / 65535.0 * 2.0 - 1.0
    };
    let across = Vec4::new(part.x, part.x - 1.0, part.x, part.x - 1.0);
    let along = Vec4::new(part.y, part.y, part.y - 1.0, part.y - 1.0);
    let heights = slopes(0) * across + slopes(16) * along;
    let fade = part * part * part * (part * (part * 6.0 - 15.0) + 10.0);
    let rows = heights.xz() + (heights.yw() - heights.xz()) * fade.x;
    1.84 * (rows.x + (rows.y - rows.x) * fade.y)
}

/// Layers of noise, each twice as fine and half as strong. Around 0.5, mostly from 0.3 to 0.7.
pub(super) fn fbm(at: Vec2, period: (i32, i32), octaves: u32, seed: u32) -> f32 {
    let mut period = IVec2::from(period);
    let (mut sum, mut strength) = (0.0, 0.25);
    for octave in 0..octaves {
        sum += strength * gradient(at, period, seed + octave);
        period *= 2;
        strength *= 0.5;
    }
    0.5 + sum
}

/// Distances to the closest and the second closest of points strewn one in each cell, in cells.
pub(super) fn cells(at: Vec2, period: i32, seed: u32) -> [f32; 2] {
    let at = at * period as f32;
    let cell = below(at);
    let mut found = [f32::INFINITY; 2];
    for y in -1..=1 {
        for x in -1..=1 {
            let cell = cell + IVec2::new(x, y);
            let h = hash(wrap(cell, IVec2::splat(period)), seed);
            let point = cell.as_vec2() + Vec2::new(share(h), share(h >> 16));
            let away = point.distance(at);
            if away < found[0] {
                found = [away, found[0]];
            } else if away < found[1] {
                found[1] = away;
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noises_repeat_and_vary() {
        let mut lowest = f32::INFINITY;
        let mut highest = f32::NEG_INFINITY;
        for n in 0..200 {
            let at = Vec2::new(n as f32 / 200.0, (n * 7 % 200) as f32 / 200.0);
            let next = at + Vec2::new(1.0, -1.0);
            let value = fbm(at, (5, 3), 4, 1);
            assert!((value - fbm(next, (5, 3), 4, 1)).abs() < 1e-3);
            let (near, far) = (cells(at, 6, 2), cells(next, 6, 2));
            assert!((near[0] - far[0]).abs() < 1e-3 && near[0] <= near[1]);
            lowest = lowest.min(value);
            highest = highest.max(value);
        }
        assert!(lowest > 0.0 && lowest < 0.4, "{lowest}");
        assert!(highest < 1.0 && highest > 0.6, "{highest}");
    }
}
