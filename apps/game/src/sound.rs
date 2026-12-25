//! Tells the mixer what the race sounds like. The mixer plays on the thread of the sound card.

mod follow;
mod label;
mod output;

use bevy::prelude::*;
use sim::Event;
use sound::{Answer, SINGLE, Scene, Starter, TWIN};

use crate::Screen;
use crate::race::{Advance, Driving, Happened, Show};
use crate::settings::Settings;
use crate::views::View;
use follow::{Follower, Watcher, karts};
pub use output::Output;
use output::Speaker;

pub fn plugin(app: &mut App) {
    app.init_resource::<Settings>()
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
            follower: Follower::default(),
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
    playing.speaker.tell(Scene {
        views: driving.views().len(),
        karts: karts(&driving, watcher),
        cues,
        volume: settings.volume.gain(),
    });
}
