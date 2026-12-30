//! What a race looked like, for whoever wants to see it again.

mod codec;

use std::ops::Range;
use std::sync::Arc;

use input::DriveInput;
use sim::{
    Body, Charge, Event, Grid, Items, Kart, Motion, Race, Snapshot, TICKS_PER_SECOND, Tick, Tuning,
};
use track::Track;

use crate::recording::Setup;

/// Ticks between two states when nothing happens. The karts go straight in between.
const STRIDE: i64 = 6;
/// Half an hour. What comes after is raced but not kept.
const LAST: Tick = Tick::new(30 * 60 * TICKS_PER_SECOND);

/// What tells a race from the others in a list.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// In seconds since 1970.
    pub raced_at: u64,
    /// Its name in the catalogue.
    pub track: String,
    /// Of the players here, in their order.
    pub standings: Vec<Standing>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    /// From 1.
    pub place: u8,
    /// In seconds. None for a race that was not finished.
    pub time: Option<f32>,
}

/// The states of a race, whoever decided them. Nothing is simulated again, so it looks the same
/// once the driving has changed.
#[derive(Clone, Debug)]
pub struct Tape {
    source: Arc<str>,
    track: Arc<Track>,
    grid: Grid,
    items: Items,
    /// The karts of the players here.
    players: Range<usize>,
    /// In order, at least one.
    states: Vec<Still>,
    /// The state of the last tick, unless it is kept.
    passing: Option<Still>,
    /// With the tick after which they are known, in order.
    events: Vec<(Tick, Event)>,
}

/// The race at a tick.
#[derive(Clone, Debug)]
struct Still {
    state: Snapshot,
    /// What the karts were asked to get there, in their order.
    asked: Vec<DriveInput>,
}

impl Tape {
    pub fn new(setup: &Setup, players: Range<usize>) -> Self {
        Self {
            source: setup.source.clone(),
            track: setup.track.clone(),
            grid: setup.grid.clone(),
            items: setup.items(),
            players,
            states: vec![Still {
                state: setup.race().snapshot(),
                asked: vec![DriveInput::default(); setup.grid().get()],
            }],
            passing: None,
            events: Vec::new(),
        }
    }

    /// Keeps what a tick led to. The server may have moved the race back.
    pub fn watch(&mut self, race: &Race, asked: &[DriveInput], events: &[Event]) {
        let now = race.tick();
        // The first state, on the grid, always stays.
        if now == Tick::default() || now > LAST {
            return;
        }
        let before = self.passing.take().filter(|still| still.state.tick < now);
        while self.last() >= now {
            self.states.pop();
        }
        let known = self.events.partition_point(|(at, _)| *at < now);
        self.events.truncate(known);
        self.events.extend(events.iter().map(|event| (now, *event)));
        let state = race.snapshot();
        // Shocks and returns to the road are sudden, and so is what comes out of a box.
        let last = before.as_ref().or(self.states.last());
        let is_sudden = !events.is_empty() || last.is_none_or(|still| plays(&still.state, &state));
        if is_sudden {
            self.states.extend(before);
        }
        let still = Still {
            state,
            asked: asked.to_vec(),
        };
        if is_sudden || now.since(self.last()) >= STRIDE {
            self.states.push(still);
        } else {
            self.passing = Some(still);
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn players(&self) -> Range<usize> {
        self.players.clone()
    }

    /// Of the last state.
    pub fn last(&self) -> Tick {
        self.states
            .last()
            .map_or(Tick::default(), |last| last.state.tick)
    }

    pub fn label(&self, track: String, raced_at: u64) -> Label {
        let mut race = self.race();
        if let Some(last) = self.states.last() {
            show(&mut race, &last.state);
        }
        let ranking = race.ranking();
        let karts = race
            .karts()
            .filter(|(id, _)| self.players.contains(&id.index()));
        let standings = karts.map(|(id, kart)| Standing {
            place: ranking.iter().take_while(|other| **other != id).count() as u8 + 1,
            time: race.time_of(kart),
        });
        Label {
            raced_at,
            track,
            standings: standings.collect(),
        }
    }

    fn race(&self) -> Race {
        Race::new(
            self.track.clone(),
            self.grid.clone(),
            Tuning::default(),
            self.items,
        )
    }

    /// The place of the first state after a tick.
    fn after(&self, tick: Tick) -> usize {
        self.states
            .partition_point(|still| still.state.tick <= tick)
    }

    fn at(&self, tick: Tick) -> Snapshot {
        let after = self.after(tick);
        let from = &self.states[after.saturating_sub(1)].state;
        let Some(Still { state: to, .. }) = self.states.get(after) else {
            return from.clone();
        };
        let past = tick.since(from.tick).max(0) as u32;
        let share = past as f32 / to.tick.since(from.tick) as f32;
        let karts = from.karts.iter().zip(&to.karts);
        Snapshot {
            tick: tick.max(from.tick),
            karts: karts
                .map(|(from, to)| between(from, to, share, past))
                .collect(),
            boxes: from.boxes.clone(),
        }
    }
}

/// Whether an item was drawn, thrown or met between two states.
fn plays(from: &Snapshot, to: &Snapshot) -> bool {
    let mut karts = from.karts.iter().zip(&to.karts);
    from.boxes != to.boxes || karts.any(|(from, to)| from.bag != to.bag)
}

/// `past` ticks after the first state.
fn between(from: &Kart, to: &Kart, share: f32, past: u32) -> Kart {
    let mut kart = *from;
    if let Motion::Drifting { charge, .. } = &mut kart.motion {
        *charge = Charge(charge.0 + past);
    }
    let (a, b) = (from.body, to.body);
    kart.body = Body {
        position: a.position.lerp(b.position, share),
        velocity: a.velocity.lerp(b.velocity, share),
        orientation: a.orientation.slerp(b.orientation, share).normalize(),
        spin: a.spin.lerp(b.spin, share),
        steer: a.steer + (b.steer - a.steer) * share,
    };
    kart
}

/// States are checked when a tape is read, so one that is refused only leaves the picture still.
fn show(race: &mut Race, state: &Snapshot) {
    let shown = race.restore(state);
    debug_assert!(shown.is_ok(), "{shown:?}");
}

/// A tape and where it is.
#[derive(Clone, Debug)]
pub struct Playback {
    tape: Arc<Tape>,
    race: Race,
}

impl Playback {
    pub fn new(tape: Arc<Tape>) -> Self {
        let mut playback = Self {
            race: tape.race(),
            tape,
        };
        playback.seek(Tick::default());
        playback
    }

    pub fn tape(&self) -> &Tape {
        &self.tape
    }

    pub fn race(&self) -> &Race {
        &self.race
    }

    /// What the karts are asked, in their order.
    pub fn asked(&self) -> &[DriveInput] {
        let after = self.tape.after(self.race.tick());
        &self.tape.states[after.saturating_sub(1)].asked
    }

    pub fn is_over(&self) -> bool {
        self.race.tick() >= self.tape.last()
    }

    /// Shows the next tick and tells what happened during it, or stays at the end.
    pub fn step(&mut self) -> Vec<Event> {
        if self.is_over() {
            return Vec::new();
        }
        let now = self.race.tick().next();
        show(&mut self.race, &self.tape.at(now));
        let events = &self.tape.events;
        let from = events.partition_point(|(at, _)| *at < now);
        let to = events.partition_point(|(at, _)| *at <= now);
        events[from..to].iter().map(|(_, event)| *event).collect()
    }

    /// Goes to a tick, or to the closest one.
    pub fn seek(&mut self, tick: Tick) {
        let first = self.tape.states[0].state.tick;
        let tick = tick.max(first).min(self.tape.last());
        show(&mut self.race, &self.tape.at(tick));
    }
}
