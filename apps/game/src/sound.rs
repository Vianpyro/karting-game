//! Tells the mixer what the race sounds like. The mixer plays on the thread of the sound card.

mod follow;
mod label;
mod output;
mod preview;

use bevy::prelude::*;
use sim::Event;
use sound::{Answer, SINGLE, Scene, Starter, TWIN};

use crate::Screen;
use crate::menu::{Desk, Page};
use crate::pace::Attention;
use crate::race::{Advance, Driving, Happened, Show};
use crate::settings::{Row, Settings};
use crate::views::View;
use follow::{Follower, Watcher, karts};
pub(crate) use output::Cards;
pub use output::Output;
use output::{Speaker, look_for_cards};

pub fn plugin(app: &mut App) {
    app.init_resource::<Settings>()
        .init_resource::<Desk>()
        .init_resource::<Cards>()
        .add_plugins(label::plugin)
        .add_systems(
            OnEnter(Screen::Race),
            start.in_set(Show).run_if(resource_exists::<Output>),
        )
        .add_systems(OnExit(Screen::Race), |mut commands: Commands| {
            commands.remove_resource::<Playing>();
        })
        .add_systems(
            FixedUpdate,
            tell.after(Advance).run_if(
                resource_exists::<Driving>
                    .and_then(resource_exists::<Output>)
                    .and_then(resource_exists::<Playing>),
            ),
        )
        .add_systems(
            Update,
            (
                look_for_cards,
                (change_card.run_if(resource_changed::<Settings>), listen)
                    .chain()
                    .run_if(resource_exists::<Output>),
            ),
        );
}

/// The race that is heard. It fades out when this goes.
#[derive(Resource)]
struct Playing {
    speaker: Speaker,
    follower: Follower,
    karts: usize,
}

impl Playing {
    fn new(output: &Output, driving: &Driving) -> Self {
        let views = driving.views().len();
        let karts = driving.race().grid().get();
        let starters: Vec<_> = (0..karts)
            .map(|kart| Starter {
                engine: if kart % 2 == 0 { &TWIN } else { &SINGLE },
                answer: if views == 1 && driving.views().contains(&kart) {
                    Answer::Exact
                } else {
                    Answer::Loose
                },
            })
            .collect();
        Self {
            speaker: output.play(&starters),
            follower: Follower::new(driving.views()),
            karts,
        }
    }
}

fn start(mut commands: Commands, output: Res<Output>, driving: Res<Driving>) {
    commands.insert_resource(Playing::new(&output, &driving));
}

fn change_card(
    settings: Res<Settings>,
    driving: Option<Res<Driving>>,
    mut output: ResMut<Output>,
    playing: Option<ResMut<Playing>>,
) {
    let chosen = settings.card.as_ref();
    if output.is_for(chosen) {
        return;
    }
    *output = Output::open(chosen);
    if let (Some(mut playing), Some(driving)) = (playing, driving) {
        *playing = Playing::new(&output, &driving);
    }
}

fn tell(
    driving: Res<Driving>,
    output: Res<Output>,
    settings: Res<Settings>,
    attention: Attention,
    cameras: Query<&Transform, With<View>>,
    mut happened: MessageReader<Happened>,
    mut playing: ResMut<Playing>,
) {
    let race = driving.race();
    // A workshop can change the grid without leaving the race.
    if playing.karts != race.grid().get() {
        *playing = Playing::new(&output, &driving);
    }
    let contacts = happened.read().filter_map(|happened| match happened.event {
        Event::Contact { karts, speed, .. } => Some((karts, speed)),
        Event::Kart(..) => None,
    });
    let Some(cues) = playing.follower.follow(race, contacts) else {
        return;
    };
    // The mixer smooths the rest over a longer time than two ticks.
    if cues.is_empty() && !race.tick().count().is_multiple_of(2) {
        return;
    }
    let watcher = match cameras.single() {
        Ok(camera) => Watcher::Alone(*camera),
        Err(_) => Watcher::Together,
    };
    playing.speaker.tell(Scene {
        views: driving.views().len(),
        karts: karts(&driving, watcher),
        cues,
        volume: settings.gain(attention.focus()),
        taste: settings.levels.taste(),
    });
}

/// What is heard while the sound is set in the lobby.
struct Preview {
    speaker: Speaker,
    row: Row,
    /// Seconds since this line was chosen.
    at: f32,
}

fn listen(
    desk: Res<Desk>,
    screen: Res<State<Screen>>,
    output: Res<Output>,
    settings: Res<Settings>,
    attention: Attention,
    time: Res<Time<Real>>,
    mut preview: Local<Option<Preview>>,
) {
    let row = match (*desk, screen.get()) {
        (Desk::Open(row), Screen::Lobby) if Page::of(row) == Page::Sound => row,
        _ => {
            *preview = None;
            return;
        }
    };
    if output.is_changed() {
        *preview = None;
    }
    let playing = preview.get_or_insert_with(|| {
        let starter = |engine, answer| Starter { engine, answer };
        let karts = [
            starter(&TWIN, Answer::Exact),
            starter(&SINGLE, Answer::Loose),
        ];
        Preview {
            speaker: output.play(&karts),
            row,
            at: 0.0,
        }
    });
    if playing.row != row {
        (playing.row, playing.at) = (row, 0.0);
    }
    let from = playing.at;
    playing.at += time.delta_secs();
    let volume = settings.gain(attention.focus());
    let taste = settings.levels.taste();
    let scene = preview::scene(row, from, playing.at, volume, taste);
    playing.speaker.tell(scene);
}
