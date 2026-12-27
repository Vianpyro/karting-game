//! Obeys the commands and gathers what the windows show. Runs without a window.

use std::collections::VecDeque;
use std::time::Instant;

use bevy::app::RunFixedMainLoopSystems;
use bevy::diagnostic::{
    DiagnosticsStore, SystemInfo, SystemInformationDiagnosticsPlugin as Sysinfo,
};
use bevy::ecs::system::SystemParam;
use bevy::input::InputSystems;
use bevy::input::keyboard::Key;
use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::time::TimeSystems;
use bevy::window::PrimaryWindow;
use sim::{KartId, Race};

use super::command::{Command, help, parse};
use super::files::{Folders, Read};
use super::journal::{Events, Logs};
use super::metrics::{Cost, FrameRate, Metrics, Phase, Stopwatch};
use super::preferences::{Mode, Preferences, Shown};
use super::report::{self, Machine};
use super::telemetry::Telemetry;
use super::tool::Tool;
use crate::Screen;
use crate::pace::{Pace, Wait};
use crate::race::{Advance, Driving, Happened, Show};

/// Reads the shortcuts, before a text field takes the keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct ReadKeys;

/// Executes [`Command`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct Obey;

/// Follows the race after each tick.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct Follow;

pub fn plugin(app: &mut App) {
    if !app.world().contains_resource::<Folders>()
        && let Some(folders) = Folders::of_the_player()
    {
        app.insert_resource(folders);
    }
    app.init_resource::<Mode>()
        .init_resource::<Preferences>()
        .init_resource::<Inspected>()
        .init_resource::<Replies>()
        .init_resource::<Logs>()
        .init_resource::<Events>()
        .init_resource::<Telemetry>()
        .init_resource::<Metrics>()
        .init_resource::<FrameRate>()
        .init_resource::<Stopwatch>()
        .init_resource::<Cost>()
        .init_resource::<Pace>()
        .add_message::<Command>()
        .add_systems(PreStartup, load)
        .add_systems(First, (count_frame, start_frame).after(TimeSystems))
        .add_systems(PreUpdate, read_keys.in_set(ReadKeys).after(InputSystems))
        .add_systems(
            RunFixedMainLoop,
            (
                end(Phase::Before).in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
                end(Phase::Simulation).in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
            ),
        )
        .configure_sets(
            FixedUpdate,
            Follow.after(Advance).run_if(resource_exists::<Driving>),
        )
        .add_systems(FixedUpdate, (note, follow).in_set(Follow))
        .add_systems(Update, obey.in_set(Obey))
        .add_systems(PostUpdate, end(Phase::Game).before(FirstLayout))
        .add_systems(Last, (save, end(Phase::After)).chain().before(Wait))
        .add_systems(OnEnter(Screen::Race), forget_race.in_set(Show));
    // Uses a thread of its own once per second.
    if !app.is_plugin_added::<Sysinfo>() {
        app.add_plugins(Sysinfo);
    }
    app.configure_sets(PostUpdate, FirstLayout)
        .add_plugins(super::readings::plugin);
    #[cfg(feature = "workshop")]
    app.add_plugins(super::workshop::plugin);
}

/// What places the picture comes after.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct FirstLayout;

/// The kart that windows and drawings are about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource)]
pub struct Inspected(usize);

impl Inspected {
    /// The first kart when the one asked is not in this race.
    pub fn among(self, race: &Race) -> Option<KartId> {
        let wanted = race.grid().karts().nth(self.0);
        wanted.or_else(|| race.grid().karts().next())
    }

    pub fn choose(&mut self, kart: KartId) {
        self.0 = kart.index();
    }
}

/// What the debug mode answered, for the console.
#[derive(Debug, Default, Resource)]
pub struct Replies(VecDeque<String>);

const REPLIES: usize = 200;

impl Replies {
    pub fn say(&mut self, line: impl Into<String>) {
        if self.0.len() == REPLIES {
            self.0.pop_front();
        }
        self.0.push_back(line.into());
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &String> {
        self.0.iter()
    }

    /// Reads a line of the console.
    pub fn ask(&mut self, line: &str) -> Option<Command> {
        self.say(format!("> {line}"));
        parse(line).map_err(|refusal| self.say(refusal)).ok()
    }
}

fn load(
    folders: Option<Res<Folders>>,
    mut preferences: ResMut<Preferences>,
    mut replies: ResMut<Replies>,
) {
    match folders.map(|f| f.read_preferences()) {
        Some(Read::Found(found)) => *preferences = found,
        Some(Read::Missing) | None => {}
        Some(Read::Unusable(why)) => {
            warn!("the debug preferences cannot be used: {why}");
            replies.say("Préférences illisibles : celles d'origine sont utilisées.");
        }
    }
}

/// Seconds without a change before the preferences are written.
const SETTLED: f32 = 2.0;

fn save(
    folders: Option<Res<Folders>>,
    preferences: Res<Preferences>,
    time: Res<Time<Real>>,
    mut exits: MessageReader<AppExit>,
    mut written: Local<Option<Preferences>>,
    mut changed: Local<Option<f32>>,
) {
    let Some(folders) = folders else { return };
    let now = time.elapsed_secs();
    let known = written.get_or_insert_with(|| preferences.clone());
    if preferences.is_changed() && *known != *preferences {
        *changed = Some(now);
    }
    let leaving = exits.read().next().is_some();
    if changed.is_some_and(|at| leaving || now - at > SETTLED) {
        *changed = None;
        known.clone_from(&preferences);
        if let Err(e) = folders.write_preferences(&preferences) {
            warn!("the debug preferences cannot be saved: {e}");
        }
    }
}

/// F3 alone opens or closes the debug mode, and F3 with a letter shows or hides a tool.
#[derive(Default)]
enum Chord {
    #[default]
    Idle,
    Held,
    Used,
}

fn read_keys(
    codes: Res<ButtonInput<KeyCode>>,
    keys: Res<ButtonInput<Key>>,
    mut chord: Local<Chord>,
    mut mode: ResMut<Mode>,
    mut preferences: ResMut<Preferences>,
) {
    if codes.just_pressed(KeyCode::F3) {
        *chord = Chord::Held;
    }
    if codes.pressed(KeyCode::F3) {
        for key in keys.get_just_pressed() {
            let Key::Character(text) = key else { continue };
            let letter = text.chars().next().map(|c| c.to_ascii_lowercase());
            let pressed = |t: &&Tool| letter.is_some() && preferences.look(**t).key == letter;
            if let Some(tool) = Tool::ALL.iter().find(pressed) {
                preferences.toggle(*tool);
                *mode = Mode::Open;
                *chord = Chord::Used;
            }
        }
    }
    if codes.just_released(KeyCode::F3) {
        if matches!(*chord, Chord::Held) {
            *mode = match *mode {
                Mode::Closed => Mode::Open,
                Mode::Open => Mode::Closed,
            };
        }
        *chord = Chord::Idle;
    }
}

/// The time a frame may take, from ADR-0014: 360 frames per second up to two views, and the rate
/// of a television beyond. A slower rate that the player chose is no delay.
pub fn budget(views: usize, pace: &Pace) -> f32 {
    /// A wait ends a little late.
    const MARGIN: f32 = 1.1;
    let aim: f32 = if views <= 2 { 1e3 / 360.0 } else { 1e3 / 60.0 };
    aim.max(MARGIN * 1e3 * pace.period().as_secs_f32())
}

fn count_frame(mut rate: ResMut<FrameRate>, time: Res<Time<Real>>) {
    rate.add(time.elapsed_secs());
}

fn start_frame(
    mut watch: ResMut<Stopwatch>,
    mut metrics: ResMut<Metrics>,
    cost: Res<Cost>,
    real: Res<Time<Real>>,
    time: Res<Time<Virtual>>,
    driving: Option<Res<Driving>>,
    pace: Res<Pace>,
) {
    let Some(frame) = watch.start(Instant::now(), cost.take()) else {
        return;
    };
    let Some(driving) = driving else { return };
    metrics.add(
        real.elapsed_secs(),
        frame,
        budget(driving.views().len(), &pace),
    );
    if !time.is_paused() {
        let lost = real.delta().saturating_sub(time.max_delta());
        metrics.dropped += lost.as_secs_f32();
    }
}

fn end(phase: Phase) -> impl FnMut(ResMut<Stopwatch>) {
    move |mut watch| watch.end(phase, Instant::now())
}

fn note(
    mut happened: MessageReader<Happened>,
    mut events: ResMut<Events>,
    mut watch: ResMut<Stopwatch>,
) {
    watch.tick();
    happened.read().for_each(|event| events.add(*event));
}

fn follow(
    driving: Res<Driving>,
    inspected: Res<Inspected>,
    preferences: Res<Preferences>,
    mode: Res<Mode>,
    cost: Res<Cost>,
    mut telemetry: ResMut<Telemetry>,
) {
    let _cost = cost.measure();
    let used = |tool| preferences.is_visible(tool, *mode);
    if !used(Tool::Telemetry) && !used(Tool::Trail) {
        if !telemetry.samples().is_empty() {
            telemetry.clear();
        }
        return;
    }
    if let (Some(kart), Some(recording)) = (inspected.among(driving.race()), driving.recording()) {
        telemetry.follow(driving.race(), recording, kart);
    }
}

fn forget_race(mut events: ResMut<Events>, mut telemetry: ResMut<Telemetry>) {
    events.go_back(f32::NEG_INFINITY);
    telemetry.clear();
}

/// What a report is made of.
#[derive(SystemParam)]
struct Evidence<'w, 's> {
    driving: Option<Res<'w, Driving>>,
    inspected: ResMut<'w, Inspected>,
    metrics: ResMut<'w, Metrics>,
    events: Res<'w, Events>,
    logs: Res<'w, Logs>,
    folders: Option<Res<'w, Folders>>,
    system: Option<Res<'w, SystemInfo>>,
    adapter: Option<Res<'w, RenderAdapterInfo>>,
    diagnostics: Option<Res<'w, DiagnosticsStore>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
}

impl Evidence<'_, '_> {
    fn machine(&self) -> Machine {
        let system = self.system.as_deref();
        let adapter = self.adapter.as_deref();
        let memory = self
            .diagnostics
            .as_deref()
            .and_then(|d| d.get(&Sysinfo::PROCESS_MEM_USAGE)?.value());
        Machine {
            system: system.map_or_else(|| std::env::consts::OS.into(), |s| s.os.clone()),
            processor: system.map(|s| s.cpu.clone()).unwrap_or_default(),
            graphics: adapter
                .map(|a| format!("{} ({:?})", a.name, a.backend))
                .unwrap_or_default(),
            driver: adapter
                .map(|a| format!("{} {}", a.driver, a.driver_info))
                .unwrap_or_default(),
            window: self
                .windows
                .single()
                .map(|w| [w.physical_width(), w.physical_height()])
                .unwrap_or_default(),
            memory_gib: memory,
        }
    }

    fn write(&self) -> Result<String, Box<dyn std::error::Error>> {
        let folders = self.folders.as_deref();
        let folders = folders.ok_or("le système n'indique aucun dossier")?;
        let driving = self.driving.as_deref();
        let (machine, metrics, events) = (self.machine(), &self.metrics, &self.events);
        let text = self
            .logs
            .with(|book| report::write(&machine, metrics, driving, events, book))?;
        let mut files = vec![("rapport.json", text.into_bytes())];
        if let Some(driving) = driving
            && let Some(recording) = driving.recording()
        {
            files.push(("course.kart", recording.encode()));
            if let Some(kart) = self.inspected.among(driving.race()) {
                let mut telemetry = Telemetry::default();
                telemetry.follow(driving.race(), recording, kart);
                files.push(("telemetrie.csv", telemetry.to_csv().into_bytes()));
            }
        }
        let files: Vec<(&str, &[u8])> = files.iter().map(|(n, c)| (*n, c.as_slice())).collect();
        let folder = folders.write_report("rapport", &files)?;
        Ok(format!("Rapport enregistré dans {}", folder.display()))
    }
}

fn obey(
    mut commands: MessageReader<Command>,
    mut preferences: ResMut<Preferences>,
    mut replies: ResMut<Replies>,
    mut evidence: Evidence,
) {
    for command in commands.read() {
        match command {
            Command::Help(about) => {
                let lines = help(about);
                if lines.is_empty() {
                    replies.say("Aucune commande n'en parle.");
                }
                lines.into_iter().for_each(|line| replies.say(line));
            }
            Command::Show(tool, shown) => {
                preferences.look_mut(*tool).shown = *shown;
                let name = tool.describe().name;
                replies.say(match shown {
                    Shown::Always => format!("{name} : toujours visible."),
                    Shown::WithDebug => format!("{name} : visible en mode debug."),
                    Shown::Never => format!("{name} : caché."),
                });
            }
            Command::Pin(value) => {
                preferences.toggle_pin(*value);
                let name = value.name();
                replies.say(if preferences.pins().contains(value) {
                    format!("{name} : épinglé.")
                } else {
                    format!("{name} : plus épinglé.")
                });
            }
            Command::Apply(profile) => {
                preferences.apply(*profile);
                replies.say(format!("Profil {}.", profile.name()));
            }
            Command::Inspect(index) => {
                let driving = evidence.driving.as_ref();
                let karts = driving.map(|d| d.race().grid().karts());
                match karts.and_then(|mut all| all.nth(*index)) {
                    Some(kart) => {
                        evidence.inspected.choose(kart);
                        replies.say(format!("Kart {} inspecté.", index + 1));
                    }
                    None => replies.say(format!("Il n'y a pas de kart {}.", index + 1)),
                }
            }
            Command::ClearMetrics => {
                evidence.metrics.clear();
                replies.say("Mesures remises à zéro.");
            }
            Command::Report => {
                let written = evidence.write();
                replies.say(written.unwrap_or_else(|e| format!("Rapport non enregistré : {e}")));
            }
            #[cfg(feature = "workshop")]
            Command::Act(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_may_take_longer_from_three_views() {
        let free = Pace::default();
        assert!((budget(1, &free) - 2.78).abs() < 0.01);
        assert_eq!(budget(2, &free), budget(1, &free));
        assert!((budget(3, &free) - 16.67).abs() < 0.01);
    }

    #[test]
    fn a_rate_that_the_player_chose_is_no_delay() {
        let mut pace = Pace::default();
        pace.wait(std::time::Duration::from_millis(10), Instant::now());
        assert!((budget(1, &pace) - 11.0).abs() < 1e-3);
        assert!((budget(3, &pace) - 16.67).abs() < 0.01);
    }

    #[test]
    fn only_the_last_replies_are_kept() {
        let mut replies = Replies::default();
        (0..=REPLIES).for_each(|line| replies.say(line.to_string()));
        assert_eq!(replies.iter().count(), REPLIES);
        assert_eq!(replies.iter().next().map(String::as_str), Some("1"));
    }
}
