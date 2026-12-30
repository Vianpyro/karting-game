//! Drives karts along the road without a window, saves pictures and measures frame times.
//! Usage: film PLAYERS WIDTHxHEIGHT SECONDS DIRECTORY [DEBUG PROFILE | no-msaa | passes | inputs | standings | night | flat | road-lights | no-lights | sounds | hidden-sounds | shapes]...

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use bevy::app::ScheduleRunnerPlugin;
use bevy::camera::RenderTarget;
use bevy::diagnostic::DiagnosticsStore;
use bevy::prelude::*;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::render::render_resource::TextureFormat;
use bevy::render::renderer::{
    PendingCommandBuffers, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue,
};
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use game::debug::files::Folders;
use game::debug::preferences::{Mode, Preferences};
use game::debug::tool::Profile;
use game::devices::Device;
use game::players::LocalPlayers;
use game::race::{Driving, Inputs, ReadInputs};
use game::settings::{Detail, Headlights, InputDisplay, SeenSounds, Settings, SoundShapes, Theme};
use game::table::Table;
use game::{
    Screen, board, debug, engine, hud, input_display, lobby, race, seen_sounds, spectate, views,
};
use sim::Governance;
use wgpu::{
    Buffer, BufferDescriptor, BufferUsages, CommandEncoderDescriptor, Features, MapMode, PollType,
    QuerySet, QuerySetDescriptor, QueryType, SubmissionIndex,
};

/// Seconds of the race at which a picture is saved.
const PICTURES: [f32; 5] = [-2.0, 1.5, 7.0, 12.0, 20.0];
/// Seconds after the start, and after a picture is asked for, that are not measured.
const SETTLING: f32 = 2.0;
/// Frames the graphics card may lag behind, as in the window of the game.
const QUEUED: usize = 1;

/// A part of the picture left out to know its cost.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut {
    Msaa,
}

#[derive(Resource)]
struct Cuts(Vec<Cut>);

/// Times of one frame, in milliseconds.
struct Frame {
    whole: f32,
    /// Spent waiting for the graphics card.
    waited: f32,
    /// Spent by the graphics card on an earlier frame, when its driver tells.
    drawing: Option<f32>,
}

/// Filled by the renderer and emptied by the game.
#[derive(Resource, Clone, Default)]
struct Frames(Arc<Mutex<Vec<Frame>>>);

#[derive(Resource)]
struct Film {
    target: Handle<Image>,
    directory: String,
    seconds: f32,
    saved: usize,
    measured_from: f32,
    frames: Vec<Frame>,
    slowest: (f32, f32),
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (args, options) = args.split_at(args.len().min(4));
    let [players, size, seconds, directory] = args else {
        eprintln!(
            "usage: film PLAYERS WIDTHxHEIGHT SECONDS DIRECTORY [DEBUG PROFILE | no-msaa | passes | inputs | standings | night | flat | road-lights | no-lights | sounds | hidden-sounds | shapes]..."
        );
        std::process::exit(2);
    };
    let mut profile = None;
    let mut cuts = Vec::new();
    let mut passes = None;
    let mut held = None;
    let mut settings = Settings::default();
    // Several players would have to vote first, and nobody does.
    settings.governance = Governance::Host;
    for option in options {
        match option.as_str() {
            #[cfg(feature = "raytracing")]
            "rays" => settings.detail = Detail::Traced,
            "no-msaa" => cuts.push(Cut::Msaa),
            "passes" => passes = Some(Passes::default()),
            "standings" => held = Some(GamepadButton::North),
            "night" => settings = settings.in_theme(Theme::Dark),
            "flat" => settings.detail = Detail::Plain,
            "road-lights" => settings.headlights = Headlights::Road,
            "no-lights" => settings.headlights = Headlights::Off,
            "inputs" => settings.inputs = InputDisplay::Shown,
            "sounds" => settings.seen_sounds = SeenSounds::All,
            "hidden-sounds" => settings.seen_sounds = SeenSounds::OutOfSight,
            "shapes" => settings.sound_shapes = SoundShapes::OnePerSound,
            name => {
                profile = Profile::ALL.iter().find(|p| p.name() == name);
                if profile.is_none() {
                    let all: Vec<_> = Profile::ALL.iter().map(|p| p.name()).collect();
                    eprintln!(
                        "no-msaa, passes, inputs, standings, night, flat, road-lights, no-lights, sounds, hidden-sounds, shapes, or a profile: {}",
                        all.join(", ")
                    );
                    std::process::exit(2);
                }
            }
        }
    }
    let number = |text: &str| text.parse::<u32>().unwrap_or(1);
    let (width, height) = size.split_once('x').unwrap_or(("1280", "720"));
    let seconds = number(seconds) as f32;

    let mut app = App::new();
    app.add_plugins(
        engine::plugins()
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
    .insert_resource(settings)
    .add_plugins((
        lobby::plugin,
        race::plugin,
        views::plugin,
        spectate::plugin,
        hud::plugin,
        board::plugin,
        input_display::plugin,
        seen_sounds::plugin,
        debug::plugin,
    ))
    .add_systems(
        FixedUpdate,
        drive
            .after(ReadInputs)
            .before(race::Advance)
            .run_if(resource_exists::<Driving>),
    )
    .add_systems(
        Update,
        (aim, cut, record).run_if(resource_exists::<Driving>),
    )
    // The room only hears who decides once the first frame has asked for the race.
    .add_systems(Update, start.run_if(not(resource_exists::<Driving>)));

    #[cfg(feature = "raytracing")]
    app.add_plugins(game::rays::plugin);
    if let Some(profile) = profile {
        app.world_mut()
            .resource_mut::<Preferences>()
            .apply(*profile);
        app.insert_resource(Mode::Open);
    }
    if let Some(passes) = passes {
        app.add_plugins(RenderDiagnosticsPlugin)
            .insert_resource(passes)
            .add_systems(Update, time_passes.before(record));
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
        measured_from: SETTLING,
        frames: Vec::new(),
        slowest: (0.0, 0.0),
    })
    .insert_resource(Cuts(cuts));
    for _ in 0..number(players) {
        let mut pad = Gamepad::default();
        if let Some(button) = held {
            pad.digital_mut().press(button);
        }
        let stand_in = app.world_mut().spawn(pad).id();
        app.world_mut()
            .resource_mut::<LocalPlayers>()
            .join(Device::Gamepad(stand_in), sim::Wish::default());
    }
    // Several players would have to vote.
    app.world_mut()
        .resource_mut::<Table>()
        .govern(sim::Governance::Host);
    app.world_mut()
        .resource_mut::<NextState<Screen>>()
        .set(Screen::Race);
    let frames = Frames::default();
    app.insert_resource(frames.clone());
    app.sub_app_mut(RenderApp)
        .insert_resource(frames)
        .add_systems(RenderStartup, prepare_stamps)
        .add_systems(
            RenderGraph,
            (
                open.in_set(RenderGraphSystems::Begin),
                close
                    .after(RenderGraphSystems::Render)
                    .before(RenderGraphSystems::Submit),
            ),
        )
        .add_systems(
            Render,
            wait.after(RenderSystems::Render)
                .before(RenderSystems::Cleanup),
        );
    app.run();
}

/// Two timestamps for each frame on its way, around everything the graphics card draws.
#[derive(Resource)]
struct Stamps {
    queries: QuerySet,
    frame: u32,
    /// Closed by the renderer, not submitted yet.
    closed: Option<Buffer>,
}

impl Stamps {
    fn first(&self) -> u32 {
        self.frame % (QUEUED as u32 + 1) * 2
    }
}

fn prepare_stamps(mut commands: Commands, device: Res<RenderDevice>) {
    let needed = Features::TIMESTAMP_QUERY | Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    if device.features().contains(needed) {
        let queries = device.wgpu_device().create_query_set(&QuerySetDescriptor {
            label: None,
            ty: QueryType::Timestamp,
            count: (QUEUED as u32 + 1) * 2,
        });
        commands.insert_resource(Stamps {
            queries,
            frame: 0,
            closed: None,
        });
    }
}

fn open(
    stamps: Option<Res<Stamps>>,
    device: Res<RenderDevice>,
    mut pending: ResMut<PendingCommandBuffers>,
) {
    let Some(stamps) = stamps else { return };
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
    encoder.write_timestamp(&stamps.queries, stamps.first());
    pending.push([encoder.finish()]);
}

fn close(
    stamps: Option<ResMut<Stamps>>,
    device: Res<RenderDevice>,
    mut pending: ResMut<PendingCommandBuffers>,
) {
    let Some(mut stamps) = stamps else { return };
    let buffer = |usage| {
        device.wgpu_device().create_buffer(&BufferDescriptor {
            label: None,
            size: 16,
            usage,
            mapped_at_creation: false,
        })
    };
    let resolved = buffer(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC);
    let read = buffer(BufferUsages::MAP_READ | BufferUsages::COPY_DST);
    let first = stamps.first();
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
    encoder.write_timestamp(&stamps.queries, first + 1);
    encoder.resolve_query_set(&stamps.queries, first..first + 2, &resolved, 0);
    encoder.copy_buffer_to_buffer(&resolved, 0, &read, 0, 16);
    encoder.map_buffer_on_submit(&read, MapMode::Read, .., |_| {});
    pending.push([encoder.finish()]);
    stamps.closed = Some(read);
    stamps.frame = stamps.frame.wrapping_add(1);
}

/// Without a window nothing limits queued frames, so this does.
fn wait(
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    frames: Res<Frames>,
    mut stamps: Option<ResMut<Stamps>>,
    mut submitted: Local<VecDeque<(SubmissionIndex, Option<Buffer>)>>,
    mut last: Local<Option<Instant>>,
) {
    let closed = stamps.as_mut().and_then(|stamps| stamps.closed.take());
    submitted.push_back((queue.submit([]), closed));
    if submitted.len() <= QUEUED {
        return;
    }
    let Some((index, stamps)) = submitted.pop_front() else {
        return;
    };
    let start = Instant::now();
    let done = device.poll(PollType::Wait {
        submission_index: Some(index),
        timeout: None,
    });
    let now = Instant::now();
    let drawing = stamps.filter(|_| done.is_ok()).and_then(|read| {
        let bytes = read.get_mapped_range(..).ok()?;
        let (from, to) = bytes.split_at(8);
        let tick = |bytes: &[u8]| bytes.try_into().map(u64::from_le_bytes).ok();
        let ticks = tick(to)?.saturating_sub(tick(from)?);
        Some(ticks as f32 * queue.get_timestamp_period() * 1e-6)
    });
    if let Some(last) = last.replace(now) {
        let ms = |time: Duration| time.as_secs_f32() * 1e3;
        let mut frames = frames.0.lock().unwrap_or_else(PoisonError::into_inner);
        frames.push(Frame {
            whole: ms(now - last),
            waited: ms(now - start),
            drawing,
        });
    }
}

fn start(mut next: ResMut<NextState<Screen>>) {
    next.set(Screen::Race);
}

/// Leaves every kart to the bots.
fn drive(mut inputs: ResMut<Inputs>) {
    inputs.0.clear();
}

fn aim(
    film: Res<Film>,
    mut commands: Commands,
    mut cameras: Query<(Entity, &mut Projection, &RenderTarget), Added<Camera>>,
    default_cameras: Query<(), With<IsDefaultUiCamera>>,
) {
    // Without a window, texts over the whole screen find no camera by themselves.
    if default_cameras.is_empty()
        && let Some((first, ..)) = cameras.iter().next()
    {
        commands.entity(first).insert(IsDefaultUiCamera);
    }
    for (entity, mut projection, target) in &mut cameras {
        if target.as_image().is_some() {
            continue;
        }
        // Bevy reads the size of the target again only when the projection changes.
        projection.set_changed();
        commands
            .entity(entity)
            .insert(RenderTarget::Image(film.target.clone().into()));
    }
}

fn cut(cuts: Res<Cuts>, mut cameras: Query<&mut Msaa, Added<Camera>>) {
    if cuts.0.contains(&Cut::Msaa) {
        for mut msaa in &mut cameras {
            *msaa = Msaa::Off;
        }
    }
}

/// Time the graphics card spent in each pass, all views together. Asking for it slows the frame.
#[derive(Resource, Default)]
struct Passes {
    last: Option<Instant>,
    frames: u32,
    total: BTreeMap<String, f64>,
}

fn time_passes(store: Res<DiagnosticsStore>, mut passes: ResMut<Passes>) {
    let of_passes = || {
        store.iter().filter_map(|d| {
            let path = d.path().as_str().strip_prefix("render/")?;
            Some((path.strip_suffix("/elapsed_gpu")?, d))
        })
    };
    let latest = of_passes()
        .filter_map(|(_, d)| Some(d.measurement()?.time))
        .max();
    if latest.is_none() || latest == passes.last {
        return;
    }
    passes.last = latest;
    passes.frames += 1;
    for (name, diagnostic) in of_passes() {
        // Every view adds its own measurement, all with the time of the frame.
        let views = diagnostic.measurements().filter(|m| Some(m.time) == latest);
        *passes.total.entry(name.to_owned()).or_default() += views.map(|m| m.value).sum::<f64>();
    }
}

fn record(
    mut commands: Commands,
    driving: Res<Driving>,
    frames: Res<Frames>,
    passes: Option<Res<Passes>>,
    mut film: ResMut<Film>,
    mut exit: MessageWriter<AppExit>,
) {
    let clock = driving.race().clock();
    let new = std::mem::take(&mut *frames.0.lock().unwrap_or_else(PoisonError::into_inner));
    if clock > film.measured_from {
        for frame in &new {
            if frame.whole > film.slowest.0 {
                film.slowest = (frame.whole, clock);
            }
        }
        film.frames.extend(new);
    }
    if PICTURES.get(film.saved).is_some_and(|at| clock > *at) {
        commands
            .spawn(Screenshot::image(film.target.clone()))
            .observe(save_to_disk(format!(
                "{}/{}.png",
                film.directory, film.saved
            )));
        film.saved += 1;
        // Neither the copy nor the compression of the picture is work of the game.
        film.measured_from = film.measured_from.max(clock + SETTLING);
    }
    if clock > film.seconds {
        report(&film);
        if let Some(passes) = passes {
            let mut total: Vec<_> = passes.total.iter().collect();
            total.sort_by(|a, b| b.1.total_cmp(a.1));
            for (name, time) in total {
                println!("pass {name:<40}{:>9.3}", time / f64::from(passes.frames));
            }
        }
        exit.write(AppExit::Success);
    }
}

fn report(film: &Film) {
    let line = |name: &str, times: Vec<f32>| {
        let mut times = times;
        times.sort_by(f32::total_cmp);
        let at = |share: f64| {
            let index = (times.len() as f64 * share) as usize;
            times.get(index).copied().unwrap_or(f32::NAN)
        };
        println!(
            "{name:<14}{:>9.2}{:>9.2}{:>9.2}{:>9.2}",
            at(0.5),
            at(0.95),
            at(0.99),
            at(0.999)
        );
    };
    println!(
        "{} frames, the slowest {:.2} ms at {:.1} s",
        film.frames.len(),
        film.slowest.0,
        film.slowest.1
    );
    println!("ms               median      p95      p99    p99.9");
    let of = |time: fn(&Frame) -> f32| film.frames.iter().map(time).collect();
    line("frame", of(|f| f.whole));
    line("processor", of(|f| f.whole - f.waited));
    let drawing: Vec<f32> = film.frames.iter().filter_map(|f| f.drawing).collect();
    if drawing.is_empty() {
        println!("graphics card  not told by its driver");
    } else {
        line("graphics card", drawing);
    }
}
