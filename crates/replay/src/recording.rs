use std::sync::Arc;

use input::DriveInput;
use sim::{Event, Fingerprint, Grid, GridSize, Items, KartId, Race, TICKS_PER_SECOND, Tuning};
use track::{Track, TrackError};

/// Half an hour. What comes after is raced but not recorded.
pub const MAX_TICKS: usize = 30 * 60 * TICKS_PER_SECOND as usize;

/// Between two fingerprints, and between two states kept to go back.
pub(crate) const SECOND: usize = TICKS_PER_SECOND as usize;

/// What a race starts from. The text of the track is kept, so that a recording still plays after
/// its track has changed.
#[derive(Clone, Debug)]
pub struct Setup {
    pub(crate) source: Arc<str>,
    pub(crate) track: Arc<Track>,
    pub(crate) grid: Grid,
    tuning: Tuning,
    items: Items,
}

impl Setup {
    pub fn new(
        source: &str,
        grid: impl Into<Grid>,
        tuning: Tuning,
        items: Items,
    ) -> Result<Self, TrackError> {
        let track = Arc::new(Track::parse(source)?);
        Ok(Self::on(track, source, grid, tuning, items))
    }

    /// On a track that was already read from `source`.
    pub fn on(
        track: Arc<Track>,
        source: &str,
        grid: impl Into<Grid>,
        tuning: Tuning,
        items: Items,
    ) -> Self {
        Self {
            source: source.into(),
            track,
            grid: grid.into(),
            tuning,
            items,
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn track(&self) -> &Track {
        &self.track
    }

    pub fn grid(&self) -> GridSize {
        self.grid.size()
    }

    pub fn entrants(&self) -> &Grid {
        &self.grid
    }

    pub fn items(&self) -> Items {
        self.items
    }

    pub fn tuning(&self) -> &Tuning {
        &self.tuning
    }

    /// At its start.
    pub fn race(&self) -> Race {
        Race::new(
            self.track.clone(),
            self.grid.clone(),
            self.tuning,
            self.items,
        )
    }
}

/// A change made by hand, which no driver could ask for.
#[derive(Clone, Copy, Debug, PartialEq)]
// They are made by hand, so a recording holds few of them.
#[expect(clippy::large_enum_variant)]
pub enum Intervention {
    Tune(Tuning),
    /// At rest on the middle of the road, this far from the start line.
    Place {
        kart: KartId,
        distance: f32,
    },
    /// The kart does not take part in this tick.
    Hold(KartId),
}

impl Intervention {
    /// The same change, with its distance inside the track.
    pub(crate) fn on(self, track: &Track) -> Self {
        match self {
            Self::Place { kart, distance } => {
                let within = distance.rem_euclid(track.length());
                Self::Place {
                    kart,
                    // Rounding may give the whole length, and an infinite distance gives no number.
                    distance: if within < track.length() { within } else { 0.0 },
                }
            }
            Self::Tune(_) | Self::Hold(_) => self,
        }
    }
}

/// Everything needed to run a race again.
#[derive(Clone, Debug)]
pub struct Recording {
    pub(crate) setup: Setup,
    /// One per kart and per tick.
    pub(crate) inputs: Vec<DriveInput>,
    /// With their tick, in order.
    pub(crate) interventions: Vec<(usize, Intervention)>,
    /// After each whole second.
    pub(crate) checkpoints: Vec<Fingerprint>,
}

impl Recording {
    pub fn new(setup: Setup) -> Self {
        Self {
            setup,
            inputs: Vec::new(),
            interventions: Vec::new(),
            checkpoints: Vec::new(),
        }
    }

    /// Adds a tick that was raced elsewhere from the same setup, and led to `after`.
    pub fn add(&mut self, inputs: &[DriveInput], after: &Race) {
        if self.len() >= MAX_TICKS {
            return;
        }
        let karts = 0..self.setup.grid().get();
        let input = |kart| inputs.get(kart).copied().unwrap_or_default();
        self.inputs.extend(karts.map(input));
        if self.len().is_multiple_of(SECOND) {
            self.checkpoints.push(after.fingerprint());
        }
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// In ticks.
    pub fn len(&self) -> usize {
        self.inputs.len() / self.setup.grid().get()
    }

    pub fn is_empty(&self) -> bool {
        self.inputs.is_empty()
    }

    /// Of each kart during a tick, or nothing after the end.
    pub fn inputs(&self, tick: usize) -> &[DriveInput] {
        let karts = self.setup.grid().get();
        self.inputs
            .get(tick * karts..(tick + 1) * karts)
            .unwrap_or_default()
    }

    /// Changes made by hand, with their tick. A race without any is a genuine one.
    pub fn interventions(&self) -> &[(usize, Intervention)] {
        &self.interventions
    }

    pub(crate) fn interventions_at(&self, tick: usize) -> &[(usize, Intervention)] {
        let from = self.interventions.partition_point(|(at, _)| *at < tick);
        let to = self.interventions.partition_point(|(at, _)| *at <= tick);
        &self.interventions[from..to]
    }

    /// Forgets what happened from this tick on.
    pub(crate) fn truncate(&mut self, tick: usize) {
        self.inputs.truncate(tick * self.setup.grid().get());
        let kept = self.interventions.partition_point(|(at, _)| *at < tick);
        self.interventions.truncate(kept);
        self.checkpoints.truncate(tick / SECOND);
    }

    /// Advances `race` by the tick it has reached.
    pub(crate) fn play(&self, race: &mut Race, tick: usize) -> Vec<Event> {
        let inputs = self.inputs(tick);
        let changes = self.interventions_at(tick).iter().map(|(_, change)| change);
        advance(race, inputs, changes)
    }
}

/// The only way a race moves, whether it is driven or played again.
pub(crate) fn advance<'a>(
    race: &mut Race,
    inputs: &[DriveInput],
    interventions: impl Iterator<Item = &'a Intervention>,
) -> Vec<Event> {
    let mut held = Vec::new();
    for change in interventions {
        match *change {
            Intervention::Tune(tuning) => race.retune(tuning),
            Intervention::Place { kart, distance } => race.place(kart, distance),
            Intervention::Hold(kart) => held.push(kart),
        }
    }
    let held: Vec<_> = held
        .into_iter()
        .filter_map(|id| Some((id, *race.kart(id)?)))
        .collect();
    let events = race.step(|id| inputs.get(id.index()).copied().unwrap_or_default());
    for (id, kart) in held {
        race.put_back(id, kart);
    }
    events
}
