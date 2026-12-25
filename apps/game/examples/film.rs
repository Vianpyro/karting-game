//! Drives karts along the road without a window, saves pictures and measures frame times.
//! Usage: film PLAYERS WIDTHxHEIGHT SECONDS DIRECTORY [DEBUG PROFILE]

use std::path::Path;
use std::time::{Duration, Instant};

use bevy::app::ScheduleRunnerPlugin;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::{PollType, TextureFormat};
use bevy::render::renderer::RenderDevice;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use game::debug::files::Folders;
use game::debug::preferences::{Mode, Preferences};
use game::debug::tool::Profile;
use game::devices::Device;
use game::players::LocalPlayers;
use game::race::{Driving, Inputs, ReadInputs};
use game::{Screen, debug, hud, lobby, race, views};
use input::{Button, DriveInput, Pedal, Steer};

/// Seconds of the race at which a picture is saved.
const PICTURES: [f32; 5] = [-2.0, 1.5, 7.0, 12.0, 20.0];

#[derive(Resource)]
struct Film {
    target: Handle<Image>,
    directory: String,
    seconds: f32,
    saved: usize,
    last: Option<Instant>,
    frames: Vec<f32>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (args, profile) = args.split_at(args.len().min(4));
    let [players, size, seconds, directory] = args else {
        eprintln!("usage: film PLAYERS WIDTHxHEIGHT SECONDS DIRECTORY [DEBUG PROFILE]");
        std::process::exit(2);
    };
    let known = |name: &String| Profile::ALL.iter().find(|p| p.name() == name);
    let profile = profile.first().map(|name| {
        known(name).unwrap_or_else(|| {
            let all: Vec<_> = Profile::ALL.iter().map(|p| p.name()).collect();
            eprintln!("profiles: {}", all.join(", "));
            std::process::exit(2);
        })
    });
    let number = |text: &str| text.parse::<u32>().unwrap_or(1);
    let (width, height) = size.split_once('x').unwrap_or(("1280", "720"));
    let seconds = number(seconds) as f32;

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .disable::<WinitPlugin>(),
    )
    .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::ZERO))
    .init_state::<Screen>()
    // Never those of the player.
    .insert_resource(Folders::under(Path::new(directory)))
    .add_plugins((
        lobby::plugin,
        race::plugin,
        views::plugin,
        hud::plugin,
        debug::plugin,
    ))
    .add_systems(
        FixedUpdate,
        drive
            .after(ReadInputs)
            .before(race::Advance)
            .run_if(resource_exists::<Driving>),
    )
    .add_systems(Update, (aim, record).run_if(resource_exists::<Driving>));

    if let Some(profile) = profile {
        app.world_mut()
            .resource_mut::<Preferences>()
            .apply(*profile);
        app.insert_resource(Mode::Open);
    }
    let target = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            number(width),
            number(height),
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    app.insert_resource(Film {
        target,
        directory: directory.clone(),
        seconds,
        saved: 0,
        last: None,
        frames: Vec::new(),
    });
    for _ in 0..number(players) {
        let stand_in = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<LocalPlayers>()
            .toggle(Device::Gamepad(stand_in));
    }
    app.world_mut()
        .resource_mut::<NextState<Screen>>()
        .set(Screen::Race);
    // Without a window nothing limits queued frames.
    app.sub_app_mut(RenderApp).add_systems(
        Render,
        (|device: Res<RenderDevice>| {
            let _ = device.poll(PollType::wait_indefinitely());
        })
        .after(RenderSystems::Render)
        .before(RenderSystems::Cleanup),
    );
    app.run();
}

fn drive(driving: Res<Driving>, mut inputs: ResMut<Inputs>) {
    let race = driving.race();
    inputs.0.clear();
    inputs.0.extend(race.karts().map(|(id, kart)| {
        let offset = (id.index() % 5) as f32 * 1.6 - 3.2;
        let ahead = race.track().at(kart.progress().distance + 9.0);
        let aim = ahead.across(offset) - kart.body().position;
        let facing = kart.body().facing();
        let across = facing.x * aim.z - facing.z * aim.x;
        let steer = across.atan2(facing.x * aim.x + facing.z * aim.z) * 3.0;
        DriveInput {
            steer: Steer::new(steer),
            pedal: Pedal::Accelerate,
            drift: if steer.abs() > 0.5 {
                Button::Down
            } else {
                Button::Up
            },
            item: None,
        }
    }));
}

fn aim(
    film: Res<Film>,
    mut commands: Commands,
    mut cameras: Query<(Entity, &mut Projection), Added<Camera>>,
) {
    for (entity, mut projection) in &mut cameras {
        // Bevy reads the size of the target again only when the projection changes.
        projection.set_changed();
        commands
            .entity(entity)
            .insert(RenderTarget::Image(film.target.clone().into()));
    }
}

fn record(
    mut commands: Commands,
    driving: Res<Driving>,
    mut film: ResMut<Film>,
    mut exit: MessageWriter<AppExit>,
) {
    let clock = driving.race().clock();
    let now = Instant::now();
    if let Some(last) = film.last.replace(now)
        && clock > 2.0
    {
        film.frames.push((now - last).as_secs_f32() * 1e3);
    }
    if PICTURES.get(film.saved).is_some_and(|at| clock > *at) {
        commands
            .spawn(Screenshot::image(film.target.clone()))
            .observe(save_to_disk(format!(
                "{}/{}.png",
                film.directory, film.saved
            )));
        film.saved += 1;
        // The copy to disk is not a frame of the game.
        film.last = None;
    }
    if clock > film.seconds {
        film.frames.sort_by(f32::total_cmp);
        let at = |share: f32| film.frames[(film.frames.len() as f32 * share) as usize];
        println!(
            "{} frames, median {:.2} ms, 99th centile {:.2} ms",
            film.frames.len(),
            at(0.5),
            at(0.99)
        );
        exit.write(AppExit::Success);
    }
}
