//! The race as a station shows it, ahead of the server by the time its inputs take to arrive.

mod pace;

use std::collections::VecDeque;
use std::ops::Range;

use glam::{Quat, Vec3};
use input::DriveInput;
use protocol::race::{Inputs, MAX_LEAD, RaceId, State, WireInput};
use sim::{Body, Event, Kart, KartId, Race, SnapshotError, Tick};

use pace::Pace;

/// What is left of an error on the picture after each tick. It is gone after 100 ms.
const FADE: f32 = 0.8;
/// A larger error is shown at once, since a kart that slides so far would look worse.
const LARGEST_ERROR: f32 = 4.0;

#[derive(Debug)]
pub struct Prediction {
    id: RaceId,
    race: Race,
    /// The karts of this station.
    karts: Range<usize>,
    /// What every kart was last known to be asked. A bot drives the others, here as on the server.
    known: Vec<Option<DriveInput>>,
    /// What every kart did during the last tick run.
    asked: Vec<DriveInput>,
    /// The ticks run since the last state received, with the inputs of this station.
    pending: VecDeque<(Tick, Vec<WireInput>)>,
    confirmed: Tick,
    awaited: Tick,
    /// The bodies on the picture at the previous tick and at this one.
    shown: [Vec<Body>; 2],
    errors: Vec<Error>,
    pace: Pace,
}

/// From where a kart is to where it is shown.
#[derive(Clone, Copy, Debug, Default)]
struct Error {
    position: Vec3,
    turn: Quat,
}

#[derive(Debug, PartialEq)]
pub enum Progress {
    /// Ran a tick, which is only a guess of what happened.
    Ran(Vec<Event>),
    /// Too far ahead of the server, whose last state is a quarter of a second old.
    Waiting,
}

impl Prediction {
    /// `race` is at its start, and `karts` are those of this station.
    pub fn new(id: RaceId, race: Race, karts: Range<usize>) -> Self {
        let bodies: Vec<_> = race.karts().map(|(_, kart)| *kart.body()).collect();
        Self {
            id,
            karts,
            known: vec![None; bodies.len()],
            asked: vec![DriveInput::default(); bodies.len()],
            pending: VecDeque::with_capacity(MAX_LEAD),
            confirmed: race.tick(),
            awaited: race.tick(),
            errors: vec![Error::default(); bodies.len()],
            shown: [bodies.clone(), bodies],
            pace: Pace::default(),
            race,
        }
    }

    pub fn id(&self) -> RaceId {
        self.id
    }

    pub fn race(&self) -> &Race {
        &self.race
    }

    pub fn karts(&self) -> Range<usize> {
        self.karts.clone()
    }

    /// What each kart was asked during the last tick, by its player or by a bot.
    pub fn asked(&self) -> &[DriveInput] {
        &self.asked
    }

    /// Too far ahead of the last state to go on.
    pub fn is_waiting(&self) -> bool {
        self.pending.len() >= MAX_LEAD
    }

    /// The ticks run that the server has not confirmed yet.
    pub fn lead(&self) -> usize {
        self.pending.len()
    }

    /// How far from its real place a kart of this station is shown, in metres.
    pub fn correction(&self) -> f32 {
        let errors = self.errors[self.karts.clone()].iter();
        errors.map(|e| e.position.length()).fold(0.0, f32::max)
    }

    /// How fast the ticks have to follow each other, 1.0 being real time.
    pub fn speed(&self) -> f64 {
        self.pace.speed()
    }

    /// Runs the next tick with one input per player of this station, or none for those whose device
    /// is silent.
    pub fn drive(&mut self, players: &[Option<DriveInput>]) -> Progress {
        if self.is_waiting() {
            return Progress::Waiting;
        }
        let players = self.karts.clone().enumerate().map(|(place, _)| {
            let input = players.get(place).copied().flatten();
            WireInput::from(input)
        });
        let row: Vec<_> = players.collect();
        let tick = self.race.tick();
        let events = self.run(&row);
        self.pending.push_back((tick, row));

        self.shown.swap(0, 1);
        for error in &mut self.errors {
            error.position *= FADE;
            error.turn = Quat::IDENTITY.slerp(error.turn, FADE);
        }
        let karts = self.race.karts().zip(&self.errors);
        self.shown[1].clear();
        self.shown[1].extend(karts.map(|((_, kart), error)| {
            let mut body = *kart.body();
            body.position += error.position;
            body.orientation = (error.turn * body.orientation).normalize();
            body
        }));
        Progress::Ran(events)
    }

    /// Everything the server may not have received yet.
    pub fn outgoing(&self) -> Option<Inputs> {
        let mut missing = self.pending.iter().skip_while(|(t, _)| *t < self.awaited);
        let (first, row) = missing.next()?;
        let mut rows = vec![row.clone()];
        rows.extend(missing.map(|(_, row)| row.clone()));
        Some(Inputs {
            race: self.id,
            first: *first,
            rows,
        })
    }

    /// Goes back to what the server says, then runs again the ticks that it does not know. States
    /// that come late or from another race are ignored.
    pub fn receive(&mut self, state: &State) -> Result<(), SnapshotError> {
        let tick = state.snapshot.tick();
        if state.race != self.id || tick <= self.confirmed {
            return Ok(());
        }
        if state.inputs.len() != self.known.len() {
            return Err(SnapshotError::Grid(state.inputs.len()));
        }
        self.race.restore(&state.snapshot)?;
        self.confirmed = tick;
        self.awaited = self.awaited.max(state.awaited);
        self.pace.hear(state.awaited.since(tick));
        for (known, input) in self.known.iter_mut().zip(&state.inputs) {
            *known = (*input).into();
            if let Some(known) = known {
                known.item = None;
            }
        }
        self.pending.retain(|(at, _)| *at >= tick);
        let pending = std::mem::take(&mut self.pending);
        for (_, row) in &pending {
            self.run(row);
        }
        self.pending = pending;

        let karts = self.race.karts().zip(&self.shown[1]);
        self.errors = karts
            .map(|((_, kart), shown)| Error::between(kart.body(), shown))
            .collect();
        Ok(())
    }

    /// `t` goes from 0, the previous tick, to 1, the current one.
    pub fn between(&self, t: f32) -> impl Iterator<Item = (KartId, &Kart, Body)> {
        let [previous, current] = &self.shown;
        let shown = previous.iter().zip(current);
        self.race
            .karts()
            .zip(shown)
            .map(move |((id, kart), (from, to))| (id, kart, from.towards(to, t)))
    }

    fn run(&mut self, players: &[WireInput]) -> Vec<Event> {
        for (known, input) in self.known[self.karts.clone()].iter_mut().zip(players) {
            *known = (*input).into();
        }
        self.asked = bots::complete(&self.race, &self.known);
        self.race.step(|kart| self.asked[kart.index()])
    }
}

impl Error {
    fn between(real: &Body, shown: &Body) -> Self {
        let position = shown.position - real.position;
        if position.length() > LARGEST_ERROR {
            return Self::default();
        }
        Self {
            position,
            turn: shown.orientation * real.orientation.inverse(),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Arc;

    use input::{Pedal, Throw};
    use sim::{GridSize, Tuning};
    use track::Track;

    use super::*;

    const GO: DriveInput = DriveInput {
        steer: input::Steer::STRAIGHT,
        pedal: Pedal::Accelerate,
        drift: input::Button::Up,
        item: None,
        driving: input::DrivingMode::Automatic,
    };

    fn race() -> Race {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        Race::new(
            Arc::new(track),
            GridSize::new(2).unwrap(),
            Tuning::default(),
            sim::Items::PutAway,
        )
    }

    /// Drives the first of two karts, after `ticks` ticks.
    fn prediction(ticks: usize) -> Prediction {
        let mut prediction = Prediction::new(RaceId(7), race(), 0..1);
        (0..ticks).for_each(|_| assert_ne!(prediction.drive(&[Some(GO)]), Progress::Waiting));
        prediction
    }

    fn state(race: &Race, awaited: u32) -> State {
        State {
            race: RaceId(7),
            awaited: Tick::new(awaited),
            snapshot: race.snapshot(),
            inputs: vec![Some(GO).into(); 2],
        }
    }

    fn after(ticks: usize) -> Race {
        let mut race = race();
        for _ in 0..ticks {
            race.step(|_| GO);
        }
        race
    }

    fn first() -> KartId {
        GridSize::new(1).and_then(|grid| grid.kart(0)).unwrap()
    }

    #[test]
    fn only_what_the_server_lacks_is_sent() {
        let mut prediction = prediction(10);
        assert_eq!(prediction.id(), RaceId(7));
        assert_eq!(prediction.outgoing().unwrap().rows.len(), 10);
        prediction.receive(&state(&after(2), 6)).unwrap();
        let sent = prediction.outgoing().unwrap();
        assert_eq!((sent.first, sent.rows.len()), (Tick::new(6), 4));
        prediction.receive(&state(&after(4), 10)).unwrap();
        assert_eq!(prediction.outgoing(), None);
    }

    #[test]
    fn a_station_waits_for_a_silent_server() {
        let mut prediction = prediction(MAX_LEAD);
        assert_eq!(prediction.lead(), MAX_LEAD);
        assert_eq!(prediction.drive(&[Some(GO)]), Progress::Waiting);
        prediction.receive(&state(&after(1), 0)).unwrap();
        assert_ne!(prediction.drive(&[Some(GO)]), Progress::Waiting);
        assert_eq!(prediction.drive(&[Some(GO)]), Progress::Waiting);
    }

    #[test]
    fn a_late_state_or_one_of_another_race_is_ignored() {
        let mut prediction = prediction(5);
        prediction.receive(&state(&after(3), 3)).unwrap();
        let before = prediction.race().fingerprint();
        let mut elsewhere = after(4);
        elsewhere.place(first(), 50.0);
        let other = State {
            race: RaceId(6),
            ..state(&elsewhere, 4)
        };
        prediction.receive(&other).unwrap();
        let mut late = after(3);
        late.place(first(), 50.0);
        prediction.receive(&state(&late, 3)).unwrap();
        assert_eq!(prediction.race().fingerprint(), before);
    }

    #[test]
    fn a_state_with_too_few_inputs_is_refused() {
        let mut short = state(&after(3), 3);
        short.inputs.pop();
        assert_eq!(prediction(5).receive(&short), Err(SnapshotError::Grid(1)));
    }

    #[test]
    fn the_others_are_expected_to_go_on_without_using_their_item_again() {
        let mut state = state(&after(3), 3);
        let throwing = DriveInput {
            item: Some(Throw::Forward),
            ..GO
        };
        state.inputs[1] = Some(throwing).into();
        let mut prediction = prediction(5);
        prediction.receive(&state).unwrap();
        assert_eq!(prediction.known, [Some(GO); 2]);
    }

    /// Every kart was shown this far from where the server puts it.
    fn corrected(by: Vec3) -> (Prediction, [Vec3; 2]) {
        let mut prediction = prediction(5);
        for body in prediction.shown.iter_mut().flatten() {
            body.position -= by;
        }
        let before = shown(&prediction);
        let state = state(&after(5), 5);
        prediction.receive(&state).unwrap();
        (prediction, before)
    }

    fn shown(prediction: &Prediction) -> [Vec3; 2] {
        [0.0, 1.0].map(|t| prediction.between(t).next().unwrap().2.position)
    }

    #[test]
    fn a_correction_fades_on_the_picture() {
        let by = Vec3::new(0.0, 0.0, 3.0);
        let (mut prediction, before) = corrected(by);
        assert_eq!(shown(&prediction), before, "nothing moves at once");
        let error = |prediction: &Prediction| {
            let (_, kart, body) = prediction.between(1.0).next().unwrap();
            body.position - kart.body().position
        };
        assert!(error(&prediction).distance(-by) < 1e-4);
        assert!((prediction.correction() - 3.0).abs() < 1e-4);
        assert_eq!(prediction.lead(), 0);
        for left in [0.8, 0.64, 0.512] {
            prediction.drive(&[Some(GO)]);
            assert!(error(&prediction).distance(-by * left) < 1e-4);
        }
        (0..12).for_each(|_| drop(prediction.drive(&[Some(GO)])));
        assert!(error(&prediction).length() < 0.15);
        assert_eq!(prediction.between(1.0).count(), 2);
    }

    #[test]
    fn a_kart_that_was_far_away_is_shown_there_at_the_next_tick() {
        let (mut prediction, _) = corrected(Vec3::new(0.0, 0.0, 4.5));
        prediction.drive(&[Some(GO)]);
        let (_, kart, body) = prediction.between(1.0).next().unwrap();
        assert_eq!(body, *kart.body());
    }

    #[test]
    fn the_largest_error_still_fades() {
        let at = |z| {
            let race = race();
            let mut body = *race.karts().next().unwrap().1.body();
            body.position = Vec3::Z * z;
            body
        };
        let position = |z| Error::between(&at(0.0), &at(z)).position.z;
        assert_eq!([4.0, 4.1].map(position), [4.0, 0.0]);
    }

    #[test]
    fn an_orientation_is_corrected_by_the_shorter_way() {
        let body = |turn: Quat| {
            let mut body = *race().karts().next().unwrap().1.body();
            body.orientation = turn * body.orientation;
            body
        };
        let real = body(Quat::from_rotation_y(0.1));
        for shown in [
            Quat::from_rotation_y(0.4),
            Quat::from_rotation_y(-3.0),
            Quat::from_rotation_x(0.5),
            -Quat::from_rotation_z(1.0),
        ] {
            let away = real.orientation.angle_between(body(shown).orientation);
            let error = Error::between(&real, &body(shown));
            let left = Quat::IDENTITY.slerp(error.turn, FADE);
            assert!((left.angle_between(Quat::IDENTITY) - FADE * away).abs() < 1e-3);
        }
        let mut prediction = prediction(3);
        prediction.errors[0].turn = Quat::from_rotation_z(1.0);
        prediction.drive(&[Some(GO)]);
        let (_, kart, body) = prediction.between(1.0).next().unwrap();
        let away = body.orientation.angle_between(kart.body().orientation);
        assert!((away - 0.8).abs() < 1e-3, "{away}");
    }
}
