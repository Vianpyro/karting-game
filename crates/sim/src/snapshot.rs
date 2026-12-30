use serde::{Deserialize, Serialize};
use thiserror::Error;
use track::Track;

use crate::items::LONGEST;
use crate::kart::Kart;
use crate::race::GridSize;
use crate::time::Tick;

/// Half a year of racing, far from where counting further would overflow.
const LAST_TICK: Tick = Tick(1 << 31);

/// The whole state of a race at one tick, without its track and its tuning.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub tick: Tick,
    pub karts: Vec<Kart>,
    /// When each item box is there again.
    pub boxes: Vec<Tick>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum SnapshotError {
    #[error("the state has {0} karts, which is not the size of the grid")]
    Grid(usize),
    #[error("the state could not come from a race")]
    Impossible,
}

impl Snapshot {
    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub(crate) fn check(
        &self,
        grid: GridSize,
        boxes: usize,
        track: &Track,
    ) -> Result<(), SnapshotError> {
        if self.karts.len() != grid.get() {
            return Err(SnapshotError::Grid(self.karts.len()));
        }
        if self.tick > LAST_TICK
            || self.boxes.len() != boxes
            || self
                .boxes
                .iter()
                .any(|back| *back > self.tick.after(LONGEST))
            || !self
                .karts
                .iter()
                .all(|kart| kart.is_possible(self.tick, track))
        {
            return Err(SnapshotError::Impossible);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;
    use track::{Spot, Way};

    use super::*;
    use crate::kart::{Charge, Motion, Side};

    type Change<'a> = &'a dyn Fn(&mut Kart);

    #[test]
    fn a_state_that_no_race_reaches_is_refused() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let kart = Kart::on_grid(&track.grid()[0], &track);
        let check = |tick, change: Change| {
            let mut karts = vec![kart; 2];
            change(&mut karts[1]);
            let snapshot = Snapshot {
                tick: Tick(tick),
                karts,
                boxes: Vec::new(),
            };
            snapshot.check(GridSize::new(2).unwrap(), 0, &track)
        };
        let nan = f32::NAN;
        let drift = |charge| Motion::Drifting {
            side: Side::Left,
            charge: Charge::held(charge),
            by: crate::Drifter::Player,
        };
        let possible: [(u32, Change); 11] = [
            (1 << 31, &|_| {}),
            (9, &|k| {
                k.motion = Motion::OnGrid {
                    pressed: Some(Tick(9)),
                }
            }),
            (9, &|k| k.motion = drift(9)),
            (9, &|k| k.motion = Motion::Airborne { left: 4.0.into() }),
            (9, &|k| k.motion = Motion::Respawning { until: Tick(2409) }),
            (9, &|k| k.motion = Motion::Stranded { since: Tick(9) }),
            (9, &|k| k.protected_until = Tick(2409)),
            (9, &|k| k.motion = Motion::Rolling),
            (9, &|k| k.motion = Motion::Settling),
            (9, &|k| k.motion = Motion::Landing),
            (9, &|k| k.finished = Some(Tick(9))),
        ];
        for (index, (tick, change)) in possible.into_iter().enumerate() {
            assert_eq!(check(tick, change), Ok(()), "possible {index}");
        }
        let nowhere = Spot {
            distance: 4.0,
            way: Way::Fork(200),
        };
        let impossible: [Change; 16] = [
            &|k| k.motion = Motion::Stranded { since: Tick(10) },
            &|k| k.protected_until = Tick(2410),
            &|k| k.motion = Motion::Airborne { left: nowhere },
            &|k| {
                k.motion = Motion::OnGrid {
                    pressed: Some(Tick(10)),
                }
            },
            &|k| k.motion = drift(10),
            &|k| k.motion = Motion::Airborne { left: nan.into() },
            &|k| k.motion = Motion::Respawning { until: Tick(2410) },
            &|k| k.finished = Some(Tick(10)),
            &|k| k.body.position = Vec3::splat(nan),
            &|k| k.body.velocity = Vec3::splat(f32::INFINITY),
            &|k| k.body.orientation.x = nan,
            &|k| k.body.orientation *= 1.01,
            &|k| k.body.spin = Vec3::splat(nan),
            &|k| k.body.steer = nan,
            &|k| k.set_progress(0, nan),
            &|k| k.set_progress(10_001, 0.0),
        ];
        for (index, change) in impossible.into_iter().enumerate() {
            assert_eq!(
                check(9, change),
                Err(SnapshotError::Impossible),
                "impossible {index}"
            );
        }
        let laps = |k: &mut Kart| k.set_progress(-10_000, 0.0);
        assert_eq!(check(9, &laps), Ok(()));
        assert_eq!(
            check((1 << 31) + 1, &|_| {}),
            Err(SnapshotError::Impossible)
        );
    }
}
