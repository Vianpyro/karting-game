//! Runs the simulation at its own rate and gives the picture a state between two ticks.

use std::time::Duration;

use bevy::prelude::*;
use input::DriveInput;
use replay::{Setup, Timeline};
use sim::{Body, Event, Kart, KartId, Race, TICKS_PER_SECOND, Tuning};

use crate::Screen;
use crate::devices::Devices;
use crate::phones::Phones;
use crate::players::{LocalPlayer, LocalPlayers};

const HOUSE: &str = include_str!("../../../tracks/house.toml");
/// A slower computer slows the race down instead of falling further behind.
const TICKS_PER_FRAME: u32 = 8;
/// A kart that moves further in one tick was put back on the road.
const JUMP: f32 = 2.0;

pub fn plugin(app: &mut App) {
    app.insert_resource(Time::<Fixed>::from_hz(TICKS_PER_SECOND.into()))
        .insert_resource(Time::<Virtual>::from_max_delta(
            Duration::from_secs(1) * TICKS_PER_FRAME / TICKS_PER_SECOND,
        ))
        .init_resource::<LocalPlayers>()
        .init_resource::<Inputs>()
        .init_resource::<Runner>()
        .add_message::<Happened>()
        .add_systems(OnEnter(Screen::Race), begin.in_set(Begin))
        .configure_sets(
            OnEnter(Screen::Race),
            Show.after(Begin).run_if(resource_exists::<Driving>),
        )
        .add_systems(OnExit(Screen::Race), |mut commands: Commands| {
            commands.remove_resource::<Driving>();
        })
        .add_systems(
            FixedUpdate,
            (
                read_devices.in_set(ReadInputs),
                advance
                    .in_set(Advance)
                    .run_if(resource_equals(Runner::Players)),
            )
                .run_if(resource_exists::<Driving>),
        )
        .configure_sets(FixedUpdate, Advance.after(ReadInputs))
        .add_systems(Update, leave_or_restart.run_if(in_state(Screen::Race)));
}

/// Creates the race.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct Begin;

/// Creates what shows the race, once there is one.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct Show;

/// Fills [`Inputs`] from the devices and the phones. Whatever drives in their place comes after.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct ReadInputs;

#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct Advance;

/// Who runs the ticks of the race.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource)]
pub enum Runner {
    #[default]
    Players,
    /// The debug mode of development builds, in [`Advance`] too.
    Workshop,
}

/// Something the race told during a tick, with its clock.
#[derive(Clone, Copy, Debug, Message, PartialEq)]
pub struct Happened {
    pub clock: f32,
    pub event: Event,
}

/// One input per kart, in the order of the grid.
#[derive(Debug, Default, Resource)]
pub struct Inputs(pub Vec<DriveInput>);

/// The race on screen, and its state one tick earlier.
#[derive(Resource)]
pub struct Driving {
    previous: Race,
    timeline: Timeline,
}

impl Driving {
    pub(crate) fn new(timeline: Timeline) -> Self {
        Self {
            previous: timeline.race().clone(),
            timeline,
        }
    }

    pub fn race(&self) -> &Race {
        self.timeline.race()
    }

    pub fn previous(&self) -> &Race {
        &self.previous
    }

    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    /// Runs one tick, and tells what happened.
    pub(crate) fn tick(
        &mut self,
        run: impl FnOnce(&mut Timeline) -> Vec<Event>,
    ) -> impl Iterator<Item = Happened> {
        self.previous.clone_from(self.timeline.race());
        let events = run(&mut self.timeline);
        let clock = self.race().clock();
        events
            .into_iter()
            .map(move |event| Happened { clock, event })
    }

    /// Goes to a tick already raced.
    #[cfg(feature = "workshop")]
    pub(crate) fn seek(&mut self, tick: usize) {
        self.timeline.seek(tick.saturating_sub(1));
        self.previous.clone_from(self.timeline.race());
        self.timeline.seek(tick);
    }

    /// `t` goes from 0, the previous tick, to 1, the current one.
    pub fn between(&self, t: f32) -> impl Iterator<Item = (KartId, &Kart, Body)> {
        let pairs = self.previous.karts().zip(self.race().karts());
        pairs.map(move |((_, from), (id, to))| (id, to, blend(from.body(), to.body(), t)))
    }

    fn is_over(&self) -> bool {
        self.race().karts().all(|(_, k)| k.finished().is_some())
    }
}

fn blend(from: &Body, to: &Body, t: f32) -> Body {
    let mut body = *to;
    if from.position.distance(to.position) < JUMP {
        body.position = from.position.lerp(to.position, t);
        body.velocity = from.velocity.lerp(to.velocity, t);
        body.heading = from.heading + (to.heading - from.heading) * t;
    }
    body
}

fn begin(mut commands: Commands, players: Res<LocalPlayers>, mut next: ResMut<NextState<Screen>>) {
    let setup = players
        .grid()
        .map(|grid| Setup::new(HOUSE, grid, Tuning::default()));
    match setup {
        Some(Ok(setup)) => commands.insert_resource(Driving::new(Timeline::new(setup))),
        Some(Err(e)) => {
            error!("the track cannot be used: {e}");
            next.set(Screen::Lobby);
        }
        None => next.set(Screen::Lobby),
    }
}

fn read_devices(
    devices: Devices,
    phones: Option<Res<Phones>>,
    players: Res<LocalPlayers>,
    mut inputs: ResMut<Inputs>,
) {
    inputs.0.clear();
    let read = players.iter().map(|player| match *player {
        LocalPlayer::Holding {
            device,
            acceleration,
        } => devices.read(device, acceleration),
        LocalPlayer::Phone(key) => phones
            .as_ref()
            .map(|phones| phones.0.take(key))
            .unwrap_or_default(),
    });
    inputs.0.extend(read);
}

fn advance(
    mut driving: ResMut<Driving>,
    inputs: Res<Inputs>,
    mut happened: MessageWriter<Happened>,
) {
    happened.write_batch(driving.tick(|timeline| timeline.drive(&inputs.0, &[])));
}

fn leave_or_restart(
    devices: Devices,
    mut driving: ResMut<Driving>,
    mut next: ResMut<NextState<Screen>>,
) {
    if devices.leaving() {
        next.set(Screen::Lobby);
    } else if devices.starting() && driving.is_over() {
        *driving = Driving::new(driving.timeline.again());
    }
}
