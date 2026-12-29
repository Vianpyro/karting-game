//! Tells the mixer what the race sounds like. The mixer plays on the thread of the sound card.

mod follow;
mod label;
mod murmur;
mod output;
mod preview;

use std::time::Duration;

use bevy::prelude::*;
use sim::{Event, KartEvent};
use sound::{
    Answer, Cue, Effect, KARTS, Layer, SINGLE, Scene, Space, Starter, TWIN, Touch, Tracer,
};

use crate::Screen;
use crate::lobby::demo::Demo;
use crate::lobby::growth::Growing;
use crate::lobby::{Build, Touched};
use crate::menu::{Chosen, Desk, Page};
use crate::pace::Attention;
use crate::race::{Advance, Driving, Happened, Show};
use crate::settings::{Row, Settings};
use crate::spectate::Picture;
use crate::views::View;
use follow::{Follower, Watcher, filmed, karts, whereabouts, whereabouts_from};
pub(crate) use follow::{HEIGHT, TOUCH};
pub(crate) use output::Cards;
pub use output::Output;
use output::{Speaker, look_for_cards};

pub fn plugin(app: &mut App) {
    app.init_resource::<Settings>()
        .init_resource::<Desk>()
        .init_resource::<Cards>()
        .add_message::<Touched>()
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
                (
                    keep_card,
                    listen,
                    knock,
                    murmur::play.run_if(resource_exists::<Demo>),
                )
                    .chain()
                    .after(Build)
                    .run_if(resource_exists::<Output>),
            ),
        );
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

/// Opens the chosen card, and plays the race on it once it is there.
fn keep_card(
    settings: Res<Settings>,
    driving: Option<Res<Driving>>,
    mut output: ResMut<Output>,
    playing: Option<ResMut<Playing>>,
) {
    let chosen = settings.card.as_ref();
    if !output.is_for(chosen) {
        *output = Output::open(chosen);
    }
    // Looking at the card must not count as a change, or the preview would start again.
    if !output.bypass_change_detection().settles() {
        return;
    }
    output.set_changed();
    if let (Some(mut playing), Some(driving)) = (playing, driving) {
        *playing = Playing::new(&output, &driving);
    }
}

fn tell(
    driving: Res<Driving>,
    (output, settings): (Res<Output>, Res<Settings>),
    attention: Attention,
    (cameras, picture): (Query<(&View, &Transform)>, Option<Res<Picture>>),
    (growing, time): (Option<Single<&Growing>>, Res<Time<Real>>),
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
        // A wall answers like a kart.
        Event::Kart(kart, KartEvent::Struck(speed)) => Some(([kart; 2], speed)),
        Event::Kart(..) => None,
    });
    let Some(cues) = playing.follower.follow(race, contacts) else {
        return;
    };
    // The mixer smooths the rest over a longer time than two ticks.
    if cues.is_empty() && !race.tick().count().is_multiple_of(2) {
        return;
    }
    let is_whole = picture.is_some_and(|picture| *picture == Picture::Whole);
    let alone = cameras.single().ok().map(|(_, camera)| *camera);
    let film = cameras
        .iter()
        .find_map(|(view, camera)| (is_whole && view.rank == 0).then_some(camera));
    let taste = settings.levels.taste();
    if let Some(tracer) = &playing.tracer
        && race.tick().count().is_multiple_of(RAYS_EVERY)
        && taste[Layer::Echoes] > 0.0
    {
        tracer.ask(match film {
            Some(camera) => whereabouts_from(race, camera),
            None => whereabouts(&driving),
        });
    }
    let (views, karts) = match (film, driving.views().len(), alone) {
        (Some(camera), ..) => (1, filmed(race, camera, |kart| driving.asked(kart))),
        (None, views, Some(camera)) => (views, karts(&driving, Watcher::Alone(camera))),
        (None, views, None) => (views, karts(&driving, Watcher::Together)),
    };
    playing.speaker.tell(Scene {
        views,
        karts,
        cues,
        volume: settings.gain(attention.focus()),
        through: growing.map_or(1.0, |growing| murmur::opening(growing.done(time.elapsed()))),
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
    chosen: Chosen,
    screen: Res<State<Screen>>,
    output: Res<Output>,
    settings: Res<Settings>,
    attention: Attention,
    time: Res<Time<Real>>,
    mut preview: Local<Option<Preview>>,
) {
    let row = match (chosen.row(), screen.get()) {
        (Some(row), Screen::Lobby) if Page::of(row) == Page::Sound => row,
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
    let volume = settings.gain(attention.focus());
    let taste = settings.levels.taste();
    let scene = preview::scene(row, from, playing.at, volume, taste);
    playing.speaker.tell(scene);
}

/// Moves closer than this would rattle.
const BETWEEN_MOVES: Duration = Duration::from_millis(60);

/// The speaker stays for the race, where the last sound of the menu ends.
#[derive(Default)]
struct Knocks {
    speaker: Option<Speaker>,
    last_move: Duration,
}

fn knock(
    mut touched: MessageReader<Touched>,
    screen: Res<State<Screen>>,
    output: Res<Output>,
    settings: Res<Settings>,
    attention: Attention,
    time: Res<Time<Real>>,
    mut knocks: Local<Knocks>,
) {
    if output.is_changed() {
        knocks.speaker = None;
    }
    let mut touches: Vec<_> = touched.read().map(|Touched(touch)| *touch).collect();
    if touches.is_empty() && *screen.get() != Screen::Lobby {
        return;
    }
    let now = time.elapsed();
    touches.retain(|touch| {
        let is_kept = *touch != Touch::Move || now >= knocks.last_move + BETWEEN_MOVES;
        if is_kept && *touch == Touch::Move {
            knocks.last_move = now;
        }
        is_kept
    });
    let speaker = knocks.speaker.get_or_insert_with(|| output.play(&[], None));
    speaker.tell(Scene {
        views: 1,
        karts: [None; KARTS],
        cues: touches
            .into_iter()
            .map(|touch| Cue {
                kart: None,
                effect: Effect::Menu(touch),
            })
            .collect(),
        volume: settings.gain(attention.focus()),
        through: 1.0,
        taste: settings.levels.taste(),
    });
}
