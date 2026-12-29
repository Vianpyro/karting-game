//! Lays objects beside the lap of a track and prints the rows to add to its file, until the editor does.
//! Usage: brush TRACK FROM TO SIDE REACH GAP LOW..HIGH KINDS PAINTS SEED
//! FROM and TO are metres along the lap, SIDE is metres beyond the road, negative on the left. KINDS
//! and PAINTS are separated by commas.

use std::collections::BTreeMap;
use std::error::Error;

use glam::{Vec2, Vec3Swizzles};
use track::{Brush, ObjectKind, Paint, Track};

fn name(of: impl std::fmt::Debug) -> String {
    format!("{of:?}").to_lowercase()
}

fn named<T: Copy + std::fmt::Debug>(all: &[T], names: &str) -> Result<Vec<T>, Box<dyn Error>> {
    let find = |wanted: &str| {
        let found = all.iter().find(|one| name(one) == wanted);
        found
            .copied()
            .ok_or_else(|| format!("unknown: {wanted}").into())
    };
    names.split(',').map(find).collect()
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, from, to, side, reach, gap, sizes, kinds, paints, seed] = &args[..] else {
        return Err("brush TRACK FROM TO SIDE REACH GAP LOW..HIGH KINDS PAINTS SEED".into());
    };
    let track = Track::parse(&std::fs::read_to_string(file)?)?;
    let (low, high) = sizes.split_once("..").ok_or("sizes are LOW..HIGH")?;
    let (kinds, paints) = (named(&ObjectKind::ALL, kinds)?, named(&Paint::ALL, paints)?);
    let brush = Brush {
        kinds: &kinds,
        paints: &paints,
        sizes: low.parse()?..=high.parse()?,
        reach: reach.parse()?,
        gap: gap.parse()?,
    };
    let (from, to, side): (u32, u32, f32) = (from.parse()?, to.parse()?, side.parse()?);
    let beside = |metre: u32| {
        let road = track.at(metre as f32);
        road.across(road.half_width.copysign(side) + side).xz()
    };
    let gesture: Vec<Vec2> = (from..=to).step_by(5).map(beside).collect();
    let mut rows = BTreeMap::<_, Vec<String>>::new();
    for object in track.brushed(&brush, &gesture, seed.parse()?) {
        let row = format!(
            "[{}, {}, {}, {}]",
            object.at.x, object.at.y, object.turn, object.size
        );
        let alike = (name(object.kind), name(object.paint));
        rows.entry(alike).or_default().push(row);
    }
    for ((kind, paint), rows) in rows {
        let rows = rows.join(", ");
        println!("[[objects]]\nkind = \"{kind}\"\npaint = \"{paint}\"\nat = [{rows}]\n");
    }
    Ok(())
}
