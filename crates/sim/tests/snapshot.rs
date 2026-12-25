#![allow(clippy::unwrap_used)]

mod common;

use common::{house, race, step_with_pilots};
use sim::{GridSize, SnapshotError, Tick};

#[test]
fn a_race_goes_on_from_the_state_of_another() {
    let mut first = race(&house(), 3);
    (0..700).for_each(|_| step_with_pilots(&mut first));
    let snapshot = first.snapshot();
    assert_eq!(snapshot.tick(), first.tick());
    let mut second = race(&house(), 3);
    second.restore(&snapshot).unwrap();
    assert_eq!(second.fingerprint(), first.fingerprint());
    for race in [&mut first, &mut second] {
        (0..200).for_each(|_| step_with_pilots(race));
    }
    assert_eq!(second.fingerprint(), first.fingerprint());
}

#[test]
fn a_state_of_another_grid_changes_nothing() {
    let mut three = race(&house(), 3);
    let before = three.fingerprint();
    let mut two = race(&house(), 2);
    step_with_pilots(&mut two);
    let refused = three.restore(&two.snapshot());
    assert_eq!(refused, Err(SnapshotError::Grid(2)));
    assert_eq!(three.fingerprint(), before);
}

#[test]
fn ticks_are_counted_both_ways() {
    let [early, late] = [Tick::new(3), Tick::new(10)];
    assert_eq!((late.since(early), early.since(late)), (7, -7));
    assert_eq!((late.count(), late.next().count()), (10, 11));
}

#[test]
fn a_grid_knows_its_karts() {
    let grid = GridSize::new(2).unwrap();
    let karts: Vec<_> = (0..4).map(|index| grid.kart(index)).collect();
    let mut all = grid.karts();
    assert_eq!(karts, [all.next(), all.next(), None, None]);
    assert!(karts[1].is_some());
}
