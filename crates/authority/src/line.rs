use std::collections::BTreeMap;

use input::DriveInput;
use protocol::race::Inputs;
use sim::{TICKS_PER_SECOND, Tick};

/// Inputs further ahead are refused, which bounds what a station can make the server keep.
const FURTHEST: i64 = 60;
/// After half a second without news, the last input is no longer held.
const PATIENCE: u32 = TICKS_PER_SECOND / 2;

/// The inputs of one station, waiting for their tick.
#[derive(Debug, Default)]
pub(super) struct Line {
    waiting: BTreeMap<Tick, Vec<Option<DriveInput>>>,
    awaited: Tick,
    held: Vec<Option<DriveInput>>,
    silent: u32,
}

impl Line {
    pub(super) fn awaited(&self) -> Tick {
        self.awaited
    }

    pub(super) fn receive(&mut self, inputs: &Inputs, now: Tick) {
        let mut tick = inputs.first;
        for row in &inputs.rows {
            if tick.since(now) >= FURTHEST {
                break;
            }
            if tick >= now && tick >= self.awaited {
                let row = row.iter().copied().map(Into::into).collect();
                self.waiting.insert(tick, row);
            }
            tick = tick.next();
            // Late inputs count too, so that the station learns that it is late.
            self.awaited = self.awaited.max(tick);
        }
    }

    /// The inputs of this tick, or the last ones when they have not come. Nothing once the station
    /// is silent.
    pub(super) fn take(&mut self, now: Tick) -> &[Option<DriveInput>] {
        if let Some(row) = self.waiting.remove(&now) {
            self.held = row;
            self.silent = 0;
        } else {
            self.silent += 1;
            for input in self.held.iter_mut().flatten() {
                input.item = None;
            }
            if self.silent >= PATIENCE {
                self.held.clear();
            }
        }
        &self.held
    }
}
