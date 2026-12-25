use input::DriveInput;
use sim::{Event, Race};

use crate::recording::{Intervention, MAX_TICKS, Recording, SECOND, Setup, advance};

/// A race and its past.
#[derive(Clone, Debug)]
pub struct Timeline {
    recording: Recording,
    /// The state at the start of each second recorded. The first one is the start of the race.
    keyframes: Vec<Race>,
    race: Race,
    tick: usize,
}

/// A recording did not give the same race when played again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Divergence {
    /// The first second whose end differs.
    pub second: usize,
}

impl Timeline {
    pub fn new(setup: Setup) -> Self {
        let race = setup.race();
        Self {
            recording: Recording::new(setup),
            keyframes: vec![race.clone()],
            race,
            tick: 0,
        }
    }

    /// Plays a whole recording to check it, then goes back to its start.
    pub fn open(recording: Recording) -> (Self, Option<Divergence>) {
        let mut timeline = Self::new(recording.setup.clone());
        timeline.recording = recording;
        let mut divergence = None;
        for _ in 0..timeline.recording.len() {
            timeline.replay();
            if !timeline.tick.is_multiple_of(SECOND) || divergence.is_some() {
                continue;
            }
            let second = timeline.tick / SECOND - 1;
            let expected = timeline.recording.checkpoints.get(second);
            if expected != Some(&timeline.race.fingerprint()) {
                divergence = Some(Divergence { second });
            }
        }
        timeline.seek(0);
        (timeline, divergence)
    }

    /// The race at the tick reached.
    pub fn race(&self) -> &Race {
        &self.race
    }

    pub fn tick(&self) -> usize {
        self.tick
    }

    pub fn recording(&self) -> &Recording {
        &self.recording
    }

    /// The same start, without any past.
    pub fn again(&self) -> Self {
        Self::new(self.recording.setup.clone())
    }

    /// Runs one new tick. Driving from the past forgets what came after it.
    pub fn drive(&mut self, inputs: &[DriveInput], interventions: &[Intervention]) -> Vec<Event> {
        if self.tick < self.recording.len() {
            self.recording.truncate(self.tick);
            self.keyframes.truncate(self.tick / SECOND + 1);
        }
        let interventions = interventions.iter().map(|i| i.on(self.race.track()));
        let interventions: Vec<_> = interventions.collect();
        let recorded = self.tick < MAX_TICKS;
        if recorded {
            let karts = 0..self.recording.setup.grid().get();
            let input = |kart| inputs.get(kart).copied().unwrap_or_default();
            self.recording.inputs.extend(karts.map(input));
            let changes = interventions.iter().map(|change| (self.tick, *change));
            self.recording.interventions.extend(changes);
        }
        let events = advance(&mut self.race, inputs, interventions.iter());
        self.tick += 1;
        if recorded && self.tick.is_multiple_of(SECOND) {
            let checkpoint = self.race.fingerprint();
            self.recording.checkpoints.push(checkpoint);
            self.keep();
        }
        events
    }

    /// Runs one recorded tick, or nothing at the end of the recording.
    pub fn replay(&mut self) -> Option<Vec<Event>> {
        if self.tick >= self.recording.len() {
            return None;
        }
        let events = self.recording.play(&mut self.race, self.tick);
        self.tick += 1;
        self.keep();
        Some(events)
    }

    /// Goes to a recorded tick, or to the last one.
    pub fn seek(&mut self, tick: usize) {
        let tick = tick.min(self.recording.len());
        let nearest = tick / SECOND;
        self.race.clone_from(&self.keyframes[nearest]);
        self.tick = nearest * SECOND;
        for _ in self.tick..tick {
            self.replay();
        }
    }

    fn keep(&mut self) {
        if self.tick == self.keyframes.len() * SECOND {
            self.keyframes.push(self.race.clone());
        }
    }
}
