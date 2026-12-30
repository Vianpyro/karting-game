//! Runs the race at its own rate and gives the picture a state between two ticks.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use bevy::input::InputSystems;
use bevy::prelude::*;
use input::{DriveInput, Pedal, Throw};
use prediction::{Prediction, Progress};
use protocol::race::RaceId;
use protocol::room::{RaceView, StageView};
#[cfg(any(test, feature = "workshop"))]
use replay::Timeline;
use replay::{Playback, Recording, Setup, Tape};
use sim::{Body, Event, Governance, Items, Kart, KartId, LAPS, Race, TICKS_PER_SECOND, Tick};

use crate::Screen;
use crate::choice::{self, Offer};
use crate::devices::{Device, Devices};
use crate::phones::Phones;
use crate::players::{Control, LocalPlayers};
use crate::races::Projector;
use crate::set::Stage;
use crate::settings::Settings;
use crate::table::{Chance, Table};

/// A slower computer slows the race down instead of falling further behind.
/// Ten frames per second, as in the background, need twelve.
const TICKS_PER_FRAME: u32 = 15;

pub fn plugin(app: &mut App) {
    choice::read_catalogue(app.world_mut());
    app.init_resource::<Chance>();
    let world = app.world();
    let chance = *world.resource::<Chance>();
    match world
        .get_resource::<Offer>()
        .map(|offer| Table::new(offer, chance))
    {
        Some(Ok(table)) => _ = app.insert_resource(table),
        Some(Err(e)) => error!("the track cannot be used: {e}"),
        None => {}
    }
    app.insert_resource(Time::<Fixed>::from_hz(TICKS_PER_SECOND.into()))
        .insert_resource(Time::<Virtual>::from_max_delta(
            Duration::from_secs(1) * TICKS_PER_FRAME / TICKS_PER_SECOND,
        ))
        .init_resource::<LocalPlayers>()
        .init_resource::<Inputs>()
        .init_resource::<Pressed>()
        .add_message::<Happened>()
        .add_systems(
            OnEnter(Screen::Race),
            begin.in_set(Begin).run_if(resource_exists::<Table>),
        )
        .configure_sets(
            OnEnter(Screen::Race),
            Show.after(Begin).run_if(resource_exists::<Driving>),
        )
        .add_systems(OnExit(Screen::Race), end.in_set(End))
        .add_systems(
            OnEnter(Screen::Lobby),
            (|mut table: ResMut<Table>| table.leave_race()).run_if(resource_exists::<Table>),
        )
        .add_systems(
            PreUpdate,
            press.after(InputSystems).run_if(resource_exists::<Driving>),
        )
        .add_systems(
            FixedUpdate,
            (
                read_devices.in_set(ReadInputs),
                advance.in_set(Advance).run_if(resource_exists::<Table>),
            )
                .run_if(resource_exists::<Driving>),
        )
        .add_systems(
            FixedUpdate,
            (|mut table: ResMut<Table>| table.wait()).run_if(resource_exists::<Table>),
        )
        .configure_sets(FixedUpdate, Advance.after(ReadInputs))
        .add_systems(
            Update,
            (govern, deal).run_if(resource_exists::<Table>.and_then(resource_exists::<Settings>)),
        )
        .add_systems(
            Update,
            (leave_or_restart.run_if(resource_exists::<Driving>), follow)
                .chain()
                .in_set(Follow)
                .run_if(resource_exists::<Table>),
        );
}

/// Creates the race.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct Begin;

/// Creates what shows the race, once there is one.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct Show;

/// Forgets the race.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct End;

/// Fills [`Inputs`] from the devices and the phones. Whatever drives in their place comes after.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct ReadInputs;

#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct Advance;

/// Goes where the room is. Whatever changes the room comes before.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct Follow;

/// Something the race told during a tick, with its clock.
#[derive(Clone, Copy, Debug, Message, PartialEq)]
pub struct Happened {
    pub clock: f32,
    pub event: Event,
}

/// One input per local player, or none when their device is silent.
#[derive(Debug, Default, Resource)]
pub struct Inputs(pub Vec<Option<DriveInput>>);

/// The race on screen, and its state one tick earlier.
#[derive(Resource)]
pub struct Driving {
    /// The track file.
    source: Arc<str>,
    previous: Race,
    activity: Activity,
}

enum Activity {
    Race(Box<Live>),
    /// One that is over, seen again.
    Film(Box<Playback>),
    /// A race that is changed by hand, or played again. No room decides it.
    #[cfg(any(test, feature = "workshop"))]
    Workshop(Box<Timeline>),
}

struct Live {
    prediction: Prediction,
    /// None over the network, where the inputs of the others are not all known.
    recording: Option<Recording>,
    tape: Tape,
}

impl Driving {
    /// Reads the track of the race again.
    #[cfg(test)]
    pub(crate) fn live(view: &RaceView, recorded: bool) -> Option<Self> {
        let setup = Setup::new(
            &view.track,
            view.grid.clone(),
            sim::Tuning::default(),
            view.items,
        );
        Self::begun(setup.ok()?, view, recorded)
    }

    /// `setup` is what the race starts from.
    fn begun(setup: Setup, view: &RaceView, recorded: bool) -> Option<Self> {
        let first = usize::from(view.first);
        let karts = first..first + usize::from(view.karts);
        if karts.end > setup.grid().get() {
            return None;
        }
        let race = setup.race();
        Some(Self {
            source: setup.source().into(),
            previous: race.clone(),
            activity: Activity::Race(Box::new(Live {
                tape: Tape::new(&setup, karts.clone()),
                prediction: Prediction::new(view.id, race, karts),
                recording: recorded.then(|| Recording::new(setup)),
            })),
        })
    }

    pub(crate) fn film(tape: Arc<Tape>) -> Self {
        let source = tape.source().into();
        let playback = Playback::new(tape);
        Self {
            source,
            previous: playback.race().clone(),
            activity: Activity::Film(Box::new(playback)),
        }
    }

    #[cfg(any(test, feature = "workshop"))]
    pub(crate) fn workshop(timeline: Timeline) -> Self {
        Self {
            source: timeline.recording().setup().source().into(),
            previous: timeline.race().clone(),
            activity: Activity::Workshop(Box::new(timeline)),
        }
    }

    pub fn race(&self) -> &Race {
        match &self.activity {
            Activity::Race(live) => live.prediction.race(),
            Activity::Film(playback) => playback.race(),
            #[cfg(any(test, feature = "workshop"))]
            Activity::Workshop(timeline) => timeline.race(),
        }
    }

    pub(crate) fn source(&self) -> &str {
        &self.source
    }

    pub fn previous(&self) -> &Race {
        &self.previous
    }

    /// Ticks since the karts appeared on the grid.
    pub fn tick(&self) -> usize {
        self.race().tick().count() as usize
    }

    /// The whole race, unless it is decided elsewhere.
    pub fn recording(&self) -> Option<&Recording> {
        match &self.activity {
            Activity::Race(live) => live.recording.as_ref(),
            Activity::Film(_) => None,
            #[cfg(any(test, feature = "workshop"))]
            Activity::Workshop(timeline) => Some(timeline.recording()),
        }
    }

    /// The race that is seen again, if it is one.
    pub(crate) fn playback(&self) -> Option<&Playback> {
        match &self.activity {
            Activity::Film(playback) => Some(playback),
            Activity::Race(_) => None,
            #[cfg(any(test, feature = "workshop"))]
            Activity::Workshop(_) => None,
        }
    }

    /// Goes this many ticks forward in a race that is seen again, or back.
    pub(crate) fn wind(&mut self, ticks: i64) {
        if let Activity::Film(playback) = &mut self.activity {
            let to = i64::from(playback.race().tick().count()) + ticks;
            playback.seek(Tick::new(to.max(0) as u32));
            self.previous.clone_from(playback.race());
        }
    }

    /// What the race looked like so far, unless it was changed by hand.
    pub(crate) fn tape(&self) -> Option<&Tape> {
        match &self.activity {
            Activity::Race(live) => Some(&live.tape),
            Activity::Film(_) => None,
            #[cfg(any(test, feature = "workshop"))]
            Activity::Workshop(_) => None,
        }
    }

    /// The karts to show, those of the local players. A workshop shows them all, and a race that is
    /// seen again fills the screen.
    pub fn views(&self) -> Range<usize> {
        match &self.activity {
            Activity::Race(live) => live.prediction.karts(),
            Activity::Film(playback) => {
                let first = playback.tape().players().start;
                first..first + 1
            }
            #[cfg(any(test, feature = "workshop"))]
            Activity::Workshop(timeline) => 0..timeline.race().grid().get(),
        }
    }

    /// What a kart is asked at this tick, if it is not known yet by [`Inputs`].
    pub fn asked(&self, kart: KartId) -> Option<DriveInput> {
        match &self.activity {
            Activity::Race(live) => live.prediction.asked().get(kart.index()).copied(),
            Activity::Film(playback) => playback.asked().get(kart.index()).copied(),
            #[cfg(any(test, feature = "workshop"))]
            Activity::Workshop(timeline) => {
                let recorded = timeline.recording().inputs(timeline.tick());
                recorded.get(kart.index()).copied()
            }
        }
    }

    /// The server has said nothing for a quarter of a second.
    pub fn is_waiting(&self) -> bool {
        match &self.activity {
            Activity::Race(live) => live.prediction.is_waiting(),
            Activity::Film(_) => false,
            #[cfg(any(test, feature = "workshop"))]
            Activity::Workshop(_) => false,
        }
    }

    /// `t` goes from 0, the previous tick, to 1, the current one.
    pub fn between(&self, t: f32) -> Vec<(KartId, &Kart, Body)> {
        match &self.activity {
            Activity::Race(live) => return live.prediction.between(t).collect(),
            Activity::Film(_) => {}
            #[cfg(any(test, feature = "workshop"))]
            Activity::Workshop(_) => {}
        }
        let pairs = self.previous.karts().zip(self.race().karts());
        pairs
            .map(|((_, from), (id, to))| (id, to, from.body().towards(to.body(), t)))
            .collect()
    }

    /// None when no room decides the race.
    pub(crate) fn prediction(&self) -> Option<&Prediction> {
        match &self.activity {
            Activity::Race(live) => Some(&live.prediction),
            Activity::Film(_) => None,
            #[cfg(any(test, feature = "workshop"))]
            Activity::Workshop(_) => None,
        }
    }

    /// The race of the room that is shown, if it is one.
    pub fn id(&self) -> Option<RaceId> {
        match &self.activity {
            Activity::Race(live) => Some(live.prediction.id()),
            Activity::Film(_) => None,
            #[cfg(any(test, feature = "workshop"))]
            Activity::Workshop(_) => None,
        }
    }
}

/// The lap a kart is in, from 1.
pub(crate) fn lap_of(kart: &Kart) -> i32 {
    (kart.progress().laps + 1).clamp(1, LAPS)
}

#[cfg(any(test, feature = "workshop"))]
impl Driving {
    #[cfg(feature = "workshop")]
    pub(crate) fn timeline(&self) -> Option<&Timeline> {
        match &self.activity {
            Activity::Race(_) | Activity::Film(_) => None,
            Activity::Workshop(timeline) => Some(timeline),
        }
    }

    /// Takes the race out of its room, to change it by hand. A race over the network stays there.
    #[cfg(any(test, feature = "workshop"))]
    pub(crate) fn take_apart(&mut self) -> Option<&mut Timeline> {
        let tick = self.tick();
        if let Activity::Race(live) = &mut self.activity {
            // A race that outlasted its recording cannot be found again.
            let recording = live.recording.take_if(|r| r.len() == tick)?;
            let (mut timeline, _) = Timeline::open(recording);
            timeline.seek(usize::MAX);
            self.activity = Activity::Workshop(Box::new(timeline));
        }
        match &mut self.activity {
            Activity::Race(_) | Activity::Film(_) => None,
            Activity::Workshop(timeline) => Some(timeline),
        }
    }

    /// Runs one tick of a workshop, and tells what happened.
    pub(crate) fn tinker(
        &mut self,
        run: impl FnOnce(&mut Timeline) -> Vec<Event>,
    ) -> Vec<Happened> {
        let Activity::Workshop(timeline) = &mut self.activity else {
            return Vec::new();
        };
        self.previous.clone_from(timeline.race());
        let events = run(timeline);
        let clock = timeline.race().clock();
        events
            .into_iter()
            .map(|event| Happened { clock, event })
            .collect()
    }

    /// Goes to a tick already raced.
    #[cfg(any(test, feature = "workshop"))]
    pub(crate) fn seek(&mut self, tick: usize) {
        if let Some(timeline) = self.take_apart() {
            timeline.seek(tick.saturating_sub(1));
            let previous = timeline.race().clone();
            timeline.seek(tick);
            self.previous = previous;
        }
    }
}

/// The room may not have started yet, as when a single station opens this screen by itself.
fn begin(
    mut commands: Commands,
    mut table: ResMut<Table>,
    players: Res<LocalPlayers>,
    projector: Option<ResMut<Projector>>,
    mut next: ResMut<NextState<Screen>>,
) {
    let tape = projector.and_then(|mut projector| projector.0.take());
    if let (Some(tape), None) = (tape, table.race()) {
        commands.insert_resource(Driving::film(tape));
        return;
    }
    if table.race().is_none() {
        table.bring(players.players());
        table.start();
        table.refresh();
    }
    let recorded = table.is_home();
    let driving = table.race().and_then(|race| {
        let setup = table.setup(race);
        let setup = setup.inspect_err(|e| error!("the track cannot be used: {e}"));
        Driving::begun(setup.ok()?, race, recorded)
    });
    match driving {
        Some(driving) => commands.insert_resource(driving),
        None => next.set(Screen::Lobby),
    }
}

/// What the driver of a kart asks for.
pub(crate) fn input_of(driving: &Driving, inputs: &Inputs, kart: KartId) -> DriveInput {
    let now = inputs.0.get(kart.index()).copied().flatten();
    driving.asked(kart).or(now).unwrap_or_default()
}

fn end(mut commands: Commands, mut fixed: ResMut<Time<Fixed>>) {
    commands.remove_resource::<Driving>();
    fixed.set_timestep_hz(TICKS_PER_SECOND.into());
}

fn read_devices(
    devices: Devices,
    phones: Option<Res<Phones>>,
    players: Res<LocalPlayers>,
    mut inputs: ResMut<Inputs>,
    mut pressed: ResMut<Pressed>,
) {
    inputs.0.clear();
    let read = players.iter().map(|player| match player.control {
        Control::Holding { device, driving } => {
            let input = devices.read(device, driving)?;
            let item = pressed.0.contains(&device).then(|| toss(input.pedal));
            Some(DriveInput { item, ..input })
        }
        Control::Phone(key) => phones.as_ref()?.0.take(key),
    });
    inputs.0.extend(read);
    pressed.0.clear();
}

/// The devices whose item button was pressed since the last tick, which a frame may come without.
#[derive(Default, Resource)]
struct Pressed(Vec<Device>);

fn press(devices: Devices, mut pressed: ResMut<Pressed>) {
    pressed.0.extend(devices.throwing());
}

/// Ahead, or behind for whoever brakes. Another button would be one more to learn.
fn toss(pedal: Pedal) -> Throw {
    match pedal {
        Pedal::Brake => Throw::Backward,
        Pedal::Accelerate | Pedal::Coast => Throw::Forward,
    }
}

pub(crate) fn advance(
    mut driving: ResMut<Driving>,
    mut table: ResMut<Table>,
    inputs: Res<Inputs>,
    mut fixed: ResMut<Time<Fixed>>,
    mut happened: MessageWriter<Happened>,
) {
    let Driving {
        previous, activity, ..
    } = &mut *driving;
    let live = match activity {
        Activity::Race(live) => live,
        Activity::Film(playback) => {
            previous.clone_from(playback.race());
            let events = playback.step();
            let clock = playback.race().clock();
            happened.write_batch(events.into_iter().map(|event| Happened { clock, event }));
            return;
        }
        #[cfg(any(test, feature = "workshop"))]
        Activity::Workshop(_) => return,
    };
    let Live {
        prediction,
        recording,
        tape,
    } = &mut **live;
    let before = prediction.race().clone();
    let progress = table.run(prediction, &inputs.0);
    fixed.set_timestep_hz(f64::from(TICKS_PER_SECOND) * table.speed(prediction));
    let Progress::Ran(events) = progress else {
        return;
    };
    *previous = before;
    if let Some(recording) = recording {
        recording.add(prediction.asked(), prediction.race());
    }
    tape.watch(prediction.race(), prediction.asked(), &events);
    let clock = prediction.race().clock();
    happened.write_batch(events.into_iter().map(|event| Happened { clock, event }));
}

/// A race that is drawn keeps its rules, so the change waits for it.
fn govern(settings: Res<Settings>, mut table: ResMut<Table>, mut told: Local<Governance>) {
    if *told != settings.governance && !table.is_drawn() {
        *told = settings.governance;
        table.govern(*told);
    }
}

fn deal(settings: Res<Settings>, mut table: ResMut<Table>, mut told: Local<Items>) {
    if *told != settings.items && !table.is_drawn() {
        *told = settings.items;
        table.deal(*told);
    }
}

#[cfg_attr(not(any(test, feature = "workshop")), expect(unused_mut))]
fn leave_or_restart(
    devices: Devices,
    mut table: ResMut<Table>,
    mut players: ResMut<LocalPlayers>,
    mut driving: ResMut<Driving>,
    mut next: ResMut<NextState<Screen>>,
) {
    if devices.leaving() {
        next.set(Screen::Lobby);
    } else if devices.starting() {
        match &driving.activity {
            // The room refuses while the race is not over.
            Activity::Race(_) if table.decides() => table.start(),
            Activity::Race(_) => {
                let race = driving.race();
                let mut here = race
                    .karts()
                    .filter(|(id, _)| driving.views().contains(&id.index()));
                if here.all(|(_, kart)| kart.finished().is_some()) {
                    (0..players.len()).for_each(|player| players.vote(player, table.cup()));
                }
            }
            Activity::Film(_) => {}
            #[cfg(any(test, feature = "workshop"))]
            Activity::Workshop(timeline) => {
                let race = timeline.race();
                let over = race.karts().all(|(_, kart)| kart.finished().is_some());
                if over {
                    *driving = Driving::workshop(timeline.again());
                }
            }
        }
    }
}

/// Tells the room who plays, then goes to the screen that shows what it does. The menu stays until
/// the race can be drawn.
fn follow(
    mut table: ResMut<Table>,
    mut players: ResMut<LocalPlayers>,
    mut known: Local<Option<RaceId>>,
    driving: Option<Res<Driving>>,
    stage: Option<Res<Stage>>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
) {
    table.bring(players.players());
    table.refresh();
    let on = table.view().and_then(|view| match &view.stage {
        StageView::Race(race) => Some(race.id),
        StageView::Lobby => None,
    });
    if on.is_some() && on != *known {
        players.prepare();
    }
    *known = on;
    if !matches!(*next, NextState::Unchanged) {
        return;
    }
    let room = table.race().map(|race| race.id);
    let is_film = driving.as_ref().is_some_and(|d| d.playback().is_some());
    match (screen.get(), room) {
        (Screen::Lobby, Some(_)) if stage.is_some_and(|stage| stage.holds_back(&table)) => {}
        (Screen::Lobby, Some(_)) => next.set(Screen::Race),
        (Screen::Lobby, None) => {}
        (Screen::Race, Some(_)) if is_film => next.set(Screen::Race),
        (Screen::Race, room) => match driving.and_then(|driving| driving.id()) {
            Some(shown) if Some(shown) == room => {}
            Some(_) if room.is_some() => next.set(Screen::Race),
            Some(_) => next.set(Screen::Lobby),
            // A workshop goes on by itself.
            None => {}
        },
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use sim::{GridSize, Tick, Tuning};

    use super::*;

    /// A race of a player against a bot, with the player at the finish or not.
    pub(crate) fn finished(source: &str, is_finished: bool) -> Driving {
        let view = RaceView {
            id: RaceId(1),
            track: source.into(),
            grid: GridSize::new(2).unwrap().into(),
            first: 0,
            karts: 1,
            items: Items::PutAway,
        };
        let mut driving = Driving::live(&view, false).unwrap();
        let mut race = driving.race().clone();
        let mut state = race.snapshot();
        state.tick = Tick::new(9000);
        state.karts[0].finished = is_finished.then_some(Tick::new(8000));
        race.restore(&state).unwrap();
        if let Activity::Race(live) = &mut driving.activity {
            live.tape.watch(&race, live.prediction.asked(), &[]);
            live.prediction = Prediction::new(view.id, race, 0..1);
        }
        driving
    }

    #[test]
    fn whoever_brakes_throws_behind() {
        assert_eq!(toss(Pedal::Brake), Throw::Backward);
        assert_eq!(toss(Pedal::Accelerate), Throw::Forward);
        assert_eq!(toss(Pedal::Coast), Throw::Forward);
    }

    #[test]
    fn a_driver_is_heard_from_the_first_tick() {
        let house = include_str!("../../../tracks/house.toml");
        let setup = Setup::new(
            house,
            GridSize::new(1).unwrap(),
            Tuning::default(),
            sim::Items::PutAway,
        )
        .unwrap();
        let driving = Driving::workshop(Timeline::new(setup));
        let kart = driving.race().karts().next().unwrap().0;
        let pressing = |pedal| DriveInput {
            pedal,
            ..DriveInput::default()
        };
        let inputs = Inputs(vec![Some(pressing(Pedal::Brake))]);
        assert_eq!(
            input_of(&driving, &inputs, kart),
            pressing(Pedal::Brake),
            "nothing is recorded yet"
        );
        let now = DriveInput::default();
        assert_eq!(input_of(&driving, &Inputs::default(), kart), now);
    }
}
