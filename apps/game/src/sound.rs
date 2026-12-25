//! Tells the mixer what the race sounds like. The mixer plays on the thread of the sound card.

mod desk;
mod follow;
mod label;
mod output;
mod panel;
mod preview;

use bevy::prelude::*;
use sim::Event;
use sound::{Answer, Layer, SINGLE, Scene, Space, Starter, TWIN, Tracer};

use crate::Screen;
use crate::race::{Advance, Driving, Happened, Show};
use crate::settings::{Row, Settings};
use crate::shapes;
use crate::views::View;
use desk::Desk;
use follow::{Follower, Watcher, karts, whereabouts};
pub use output::Output;
use output::Speaker;

pub fn plugin(app: &mut App) {
    app.init_resource::<Settings>()
        .add_plugins((desk::plugin, label::plugin, panel::plugin))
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
        .add_systems(Update, listen.run_if(resource_exists::<Output>));
}

/// Ticks between two looks at the scenery, 30 each second.
const RAYS_EVERY: u32 = 4;

/// The race that is heard. It fades out when this goes.
#[derive(Resource)]
struct Playing {
    speaker: Speaker,
    /// None if the system refuses a thread, and the race then sounds as in the open.
    tracer: Option<Tracer>,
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
        let space = Space::new(shapes::solids(driving.race().track()));
        let (tracer, rays) = match Tracer::start(space) {
            Ok((tracer, rays)) => (Some(tracer), Some(rays)),
            Err(e) => {
                warn!("there will be no echoes: {e}");
                (None, None)
            }
        };
        Self {
            speaker: output.play(&starters, rays),
            tracer,
            follower: Follower::new(driving.views()),
            karts,
        }
    }
}

fn start(mut commands: Commands, output: Res<Output>, driving: Res<Driving>) {
    commands.insert_resource(Playing::new(&output, &driving));
}

fn tell(
    driving: Res<Driving>,
    output: Res<Output>,
    settings: Res<Settings>,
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
    let taste = settings.levels.taste();
    if let Some(tracer) = &playing.tracer
        && race.tick().count().is_multiple_of(RAYS_EVERY)
        && taste[Layer::Echoes] > 0.0
    {
        tracer.ask(whereabouts(&driving));
    }
    playing.speaker.tell(Scene {
        views: driving.views().len(),
        karts: karts(&driving, watcher),
        cues,
        volume: settings.volume.gain(),
        taste,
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
    time: Res<Time<Real>>,
    mut preview: Local<Option<Preview>>,
) {
    let row = match (*desk, screen.get()) {
        (Desk::Open(row), Screen::Lobby) => row,
        (Desk::Closed, _) | (_, Screen::Race) => {
            *preview = None;
            return;
        }
    };
    let playing = preview.get_or_insert_with(|| {
        let starter = |engine, answer| Starter { engine, answer };
        let karts = [
            starter(&TWIN, Answer::Exact),
            starter(&SINGLE, Answer::Loose),
        ];
        Preview {
            speaker: output.play(&karts, None),
            row,
            at: 0.0,
        }
    });
    if playing.row != row {
        (playing.row, playing.at) = (row, 0.0);
    }
    let from = playing.at;
    playing.at += time.delta_secs();
    let (volume, taste) = (settings.volume.gain(), settings.levels.taste());
    let scene = preview::scene(row, from, playing.at, volume, taste);
    playing.speaker.tell(scene);
}
