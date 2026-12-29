//! The debug mode, through the same keys and commands as a person, without a window.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy::diagnostic::{DiagnosticsPlugin, SystemInformationDiagnosticsPlugin as Sysinfo};
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::{ButtonState, InputPlugin};
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use game::debug::command::Command;
use game::debug::control::{self, Inspected, Replies};
use game::debug::files::Folders;
use game::debug::journal::Events;
use game::debug::metrics::Metrics;
use game::debug::preferences::{Mode, Preferences, Shown};
use game::debug::readings::Readings;
use game::debug::sensors::Sensors;
use game::debug::telemetry::Telemetry;
use game::debug::tool::Tool;
use game::debug::value::{Source, Value};
use game::devices::{Device, Half};
use game::players::LocalPlayers;
use game::race::Driving;
use game::settings;
use game::table::{Chance, Server, Standing, Table};
use game::{Screen, race};
use net::testing::start_server;
use protocol::invitation::RoomRequest;
use replay::{Recording, Timeline};
use sim::{Fingerprint, Governance};

struct Station {
    app: App,
    folder: PathBuf,
}

impl Station {
    /// Each test has a folder of its own, never the one of the player.
    fn new(test: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
        let _ = fs::remove_dir_all(&folder);
        Self::again(folder)
    }

    fn again(folder: PathBuf) -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, DiagnosticsPlugin, StatesPlugin, InputPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                25,
            )))
            .insert_resource(Folders::under(&folder))
            .insert_resource(Chance(1))
            .init_state::<Screen>()
            .add_plugins((settings::plugin, race::plugin, control::plugin));
        // Before anything is written where the player keeps their own files.
        assert!(
            app.world()
                .resource::<Folders>()
                .reports()
                .starts_with(&folder)
        );
        app.update();
        Self { app, folder }
    }

    fn racing(test: &str) -> Self {
        let mut station = Self::new(test);
        station.race();
        station
    }

    fn race(&mut self) {
        let world = self.app.world_mut();
        let mut players = world.resource_mut::<LocalPlayers>();
        for half in [Half::Left, Half::Right] {
            players.join(Device::Keyboard(half), sim::Wish::default());
        }
        let mut table = world.resource_mut::<Table>();
        table.govern(Governance::Host);
        table.refresh();
        self.go_to(Screen::Race);
        self.key(KeyCode::KeyW, "w", ButtonState::Pressed);
        self.key(KeyCode::ArrowUp, "", ButtonState::Pressed);
    }

    /// In real time, on a server of its own.
    async fn race_online(&mut self) {
        let server = Server(start_server().await);
        let mut table = self.app.world_mut().resource_mut::<Table>();
        table.go(&server, RoomRequest::Create).unwrap();
        self.app.insert_resource(server);
        let is_in = |world: &World| matches!(world.resource::<Table>().standing(), Standing::In(_));
        self.wait_for(is_in).await;
        let mut table = self.app.world_mut().resource_mut::<Table>();
        table.govern(Governance::Host);
        table.start();
        self.wait_for(World::contains_resource::<Driving>).await;
    }

    async fn wait_for(&mut self, reached: impl Fn(&World) -> bool) {
        for _ in 0..400 {
            if reached(self.app.world()) {
                return;
            }
            self.frames(1);
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    fn go_to(&mut self, screen: Screen) {
        let world = self.app.world_mut();
        world.resource_mut::<NextState<Screen>>().set(screen);
        self.app.update();
    }

    fn key(&mut self, key_code: KeyCode, letter: &str, state: ButtonState) {
        self.app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: match key_code {
                KeyCode::F3 => Key::F3,
                _ => Key::Character(letter.into()),
            },
            state,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        self.app.update();
    }

    fn tap(&mut self, code: KeyCode, letter: &str) {
        self.key(code, letter, ButtonState::Pressed);
        self.key(code, letter, ButtonState::Released);
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.app.update();
        }
    }

    /// Obeyed at the end of a frame.
    fn ask(&mut self, line: &str) {
        let mut replies = self.app.world_mut().resource_mut::<Replies>();
        if let Some(command) = replies.ask(line) {
            self.tell(command);
        }
    }

    fn tell(&mut self, command: Command) {
        self.app.world_mut().write_message(command);
        self.app.update();
    }

    fn last_reply(&self) -> String {
        let replies = self.app.world().resource::<Replies>();
        replies.iter().last().cloned().unwrap_or_default()
    }

    fn mode(&self) -> Mode {
        *self.app.world().resource::<Mode>()
    }

    fn preferences(&self) -> &Preferences {
        self.app.world().resource()
    }

    fn driving(&self) -> &Driving {
        self.app.world().resource()
    }

    fn tick(&self) -> usize {
        self.driving().tick()
    }

    #[cfg(feature = "workshop")]
    fn recorded(&self) -> usize {
        self.driving().recording().map_or(0, Recording::len)
    }

    fn fingerprint(&self) -> Fingerprint {
        self.driving().race().fingerprint()
    }

    fn report(&mut self) -> PathBuf {
        self.ask("rapport");
        let reports = self.app.world().resource::<Folders>().reports();
        let all = fs::read_dir(reports).into_iter().flatten().flatten();
        all.map(|entry| entry.path()).max().unwrap_or_default()
    }
}

#[test]
fn the_memory_of_the_game_is_measured() {
    let station = Station::new("memory");
    assert!(station.app.is_plugin_added::<Sysinfo>());
}

#[test]
fn f3_opens_and_closes() {
    let mut station = Station::new("f3");
    station.key(KeyCode::F3, "", ButtonState::Pressed);
    assert_eq!(station.mode(), Mode::Closed, "a letter may follow");
    station.key(KeyCode::F3, "", ButtonState::Released);
    assert_eq!(station.mode(), Mode::Open);
    station.tap(KeyCode::F3, "");
    assert_eq!(station.mode(), Mode::Closed);
}

#[test]
fn f3_and_a_letter_show_a_tool() {
    let mut station = Station::new("chord");
    let before = station.preferences().look(Tool::Colliders).shown;
    station.key(KeyCode::F3, "", ButtonState::Pressed);
    station.tap(KeyCode::KeyC, "c");
    station.key(KeyCode::F3, "", ButtonState::Released);
    assert_eq!(station.mode(), Mode::Open, "releasing F3 does not close it");
    assert_ne!(station.preferences().look(Tool::Colliders).shown, before);
    let after = station.preferences().look(Tool::Colliders).shown;
    station.tap(KeyCode::KeyC, "c");
    assert_eq!(station.preferences().look(Tool::Colliders).shown, after);
}

#[test]
fn preferences_are_kept() {
    let mut station = Station::new("kept");
    let written = |s: &Station| s.folder.join("debug.toml").exists();
    station.frames(120);
    assert!(!written(&station), "nothing has changed");
    station.ask("outil forces toujours");
    station.frames(80);
    assert!(!written(&station), "not at each change");
    station.frames(2);
    assert!(written(&station));
    let folder = station.folder.clone();
    drop(station);
    let mut station = Station::again(folder);
    let forces = |s: &Station| s.preferences().look(Tool::Forces).shown;
    assert_eq!(forces(&station), Shown::Always);

    station.tell(Command::Show(Tool::Forces, Shown::Never));
    station.app.world_mut().write_message(AppExit::Success);
    station.frames(1);
    let station = Station::again(station.folder.clone());
    assert_eq!(forces(&station), Shown::Never, "saved when leaving");
}

#[test]
fn frames_are_measured_during_a_race_only() {
    let mut station = Station::new("frames");
    station.frames(10);
    let metrics = |s: &Station| {
        let metrics = s.app.world().resource::<Metrics>();
        (metrics.frames().len(), metrics.dropped)
    };
    assert_eq!(metrics(&station), (0, 0.0));
    station.race();
    station.frames(20);
    let (frames, dropped) = metrics(&station);
    assert!(frames >= 20);
    assert_eq!(dropped, 0.0);
    // The race advances by 15 ticks at most.
    let slow = TimeUpdateStrategy::ManualDuration(Duration::from_millis(200));
    station.app.insert_resource(slow);
    station.frames(1);
    assert!((metrics(&station).1 - (0.2 - 15.0 / 120.0)).abs() < 1e-3);
    station.tell(Command::ClearMetrics);
    assert_eq!(metrics(&station), (0, 0.0));
}

#[test]
fn pinned_values_are_read_while_the_debug_mode_is_closed() {
    let mut station = Station::new("pins");
    let read = |s: &Station, value| {
        let readings = s.app.world().resource::<Readings>();
        readings.get(value).map(str::to_owned)
    };
    let reads_heat = |s: &Station| s.app.world().resource::<Sensors>().is_reading();
    station.frames(40);
    for source in Source::ALL {
        let readings = station.app.world().resource::<Readings>();
        assert!(readings.of(source).is_empty(), "nobody looks at it");
    }
    assert!(!reads_heat(&station));

    station.ask("epingler fps");
    assert_eq!(station.last_reply(), "FPS : épinglé.");
    station.ask("epingler vitesse");
    station.frames(40);
    assert_eq!(station.mode(), Mode::Closed);
    assert_eq!(read(&station, Value::FrameRate).as_deref(), Some("40"));
    assert!(reads_heat(&station));
    assert_eq!(read(&station, Value::Speed), None, "there is no race");
    station.race();
    station.frames(200);
    let speed = read(&station, Value::Speed).unwrap();
    assert!(speed.ends_with(" m/s") && speed != "0.00 m/s", "{speed}");
    assert_eq!(read(&station, Value::Average), None);

    station.ask("epingler fps");
    assert_eq!(station.last_reply(), "FPS : plus épinglé.");
    station.frames(1);
    assert_eq!(read(&station, Value::FrameRate), None);
    assert!(!reads_heat(&station), "its thread has nothing to do");
}

#[test]
fn values_change_ten_times_per_second_at_most() {
    let mut station = Station::racing("pace");
    station.ask("epingler horloge");
    let mut read = Vec::new();
    for _ in 0..40 {
        station.frames(1);
        let readings = station.app.world().resource::<Readings>();
        read.push(readings.get(Value::Clock).map(str::to_owned));
    }
    read.dedup();
    assert!((9..=12).contains(&read.len()), "{read:?} in one second");
}

#[test]
fn an_open_window_reads_its_values() {
    let mut station = Station::racing("windows");
    for tool in [Tool::Race, Tool::Kart, Tool::Performance, Tool::Network] {
        station.tell(Command::Show(tool, Shown::Always));
    }
    station.frames(10);
    let readings = station.app.world().resource::<Readings>();
    for source in Source::ALL {
        assert!(!readings.of(source).is_empty(), "{}", source.name());
        for fact in readings.of(source) {
            assert_eq!(fact.value.source(), source, "{}", fact.value.name());
        }
    }
    assert_eq!(readings.get(Value::Ping), None, "the race is not online");
}

#[tokio::test]
async fn the_connection_to_a_server_is_measured() {
    let mut station = Station::racing("network");
    station.go_to(Screen::Lobby);
    station.ask("epingler ping");
    station.race_online().await;
    let states = |world: &World| {
        let states = world.resource::<Readings>().get(Value::States);
        states.is_some_and(|states| states != "0 /s")
    };
    station.wait_for(states).await;
    let readings = station.app.world().resource::<Readings>();
    let read = |value| readings.get(value).unwrap_or_default();
    assert!(read(Value::Ping).ends_with(" ms"), "{readings:?}");
    assert_ne!(read(Value::Received), "0 kbit/s");
    assert!(read(Value::Lead).ends_with(" ticks)"), "{readings:?}");
    assert_eq!(read(Value::Room), "en ligne");
    assert!(read(Value::Server).starts_with("http://"));

    station.app.world_mut().resource_mut::<Table>().go_home();
    station.frames(10);
    let readings = station.app.world().resource::<Readings>();
    assert_eq!(readings.get(Value::Ping), None);
}

#[test]
fn the_path_is_gathered_while_it_is_shown() {
    let mut station = Station::racing("trail");
    let gathered = |s: &Station| s.app.world().resource::<Telemetry>().samples().len();
    station.tell(Command::Show(Tool::Trail, Shown::Always));
    station.frames(5);
    assert_eq!(gathered(&station), station.tick());
    station.tell(Command::Show(Tool::Trail, Shown::Never));
    station.frames(1);
    assert_eq!(gathered(&station), 0);
}

#[test]
fn watching_changes_nothing_in_the_race() {
    let (mut watched, mut alone) = (Station::racing("watched"), Station::racing("alone"));
    watched.tap(KeyCode::F3, "");
    alone.frames(2);
    for tool in Tool::ALL {
        watched.tell(Command::Show(*tool, Shown::Always));
        alone.frames(1);
    }
    for _ in 0..200 {
        watched.frames(1);
        alone.frames(1);
        assert_eq!(watched.tick(), alone.tick());
        assert_eq!(watched.fingerprint(), alone.fingerprint());
    }
    let telemetry = |s: &Station| s.app.world().resource::<Telemetry>().samples().len();
    assert_eq!(telemetry(&watched), watched.tick());
    assert_eq!(telemetry(&alone), 0, "nothing is gathered for nobody");
}

#[test]
fn a_report_holds_the_race() {
    let mut station = Station::racing("report");
    station.frames(200);
    let report = station.report();
    let (ticks, fingerprint) = (station.tick(), station.fingerprint());
    let recording = Recording::decode(&fs::read(report.join("course.kart")).unwrap()).unwrap();
    let (mut again, divergence) = Timeline::open(recording);
    assert!(divergence.is_none());
    again.seek(ticks);
    assert_eq!(again.race().fingerprint(), fingerprint);
    let csv = fs::read_to_string(report.join("telemetrie.csv")).unwrap();
    assert_eq!(csv.lines().count(), ticks + 1);
    let text = fs::read_to_string(report.join("rapport.json")).unwrap();
    let read: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_ne!(read["machine"]["system"], "");
    assert_eq!(read["race"]["ticks"], ticks);
    assert_eq!(read["race"]["altered_by_hand"], false);
    let tuning = read["race"]["tuning"].as_array().unwrap();
    assert_eq!(tuning.len(), sim::KNOBS.len());
    assert!(tuning.contains(&serde_json::json!(["top_speed", 25.0])));
}

#[test]
fn a_report_needs_no_race() {
    let mut station = Station::new("no-race");
    let report = station.report();
    assert_eq!(fs::read_dir(report).unwrap().count(), 1);
}

#[test]
fn the_console_explains_what_it_refuses() {
    let mut station = Station::racing("console");
    station.ask("inspecter 2");
    assert_eq!(station.last_reply(), "Kart 2 inspecté.");
    let inspected = station.app.world().resource::<Inspected>();
    let kart = inspected.among(station.driving().race());
    assert_eq!(kart.map(|k| k.index()), Some(1));
    station.ask("inspecter 11");
    assert_eq!(station.last_reply(), "Il n'y a pas de kart 11.");
    let before = station.preferences().clone();
    station.ask("n'importe quoi");
    assert!(!station.last_reply().starts_with('>'));
    assert_eq!(*station.preferences(), before);
}

#[test]
fn a_new_race_forgets_the_events_of_the_last() {
    let mut station = Station::racing("events");
    station.frames(220);
    let events = |s: &Station| s.app.world().resource::<Events>().iter().count();
    assert!(events(&station) > 0);
    station.go_to(Screen::Lobby);
    station.go_to(Screen::Race);
    assert_eq!(events(&station), 0);
}

#[cfg(feature = "workshop")]
mod workshop {
    use game::debug::command::Action;
    use game::debug::workshop::{Bench, MOST_BYTES, Source};
    use game::settings::Settings;
    use sim::Tuning;

    use super::*;

    const TICKS_PER_FRAME: usize = 3;

    fn bench(station: &Station) -> &Bench {
        station.app.world().resource()
    }

    fn at(ticks: usize, test: &str) -> Station {
        let mut station = Station::racing(test);
        while station.tick() < ticks {
            station.frames(1);
        }
        station
    }

    #[test]
    fn pause_then_tick_by_tick() {
        let mut station = at(300, "pause");
        station.tap(KeyCode::F5, "");
        let tick = station.tick();
        station.frames(10);
        assert_eq!(station.tick(), tick);
        for ahead in 1..=5 {
            station.tap(KeyCode::F6, "");
            station.frames(3);
            assert_eq!(station.tick(), tick + ahead);
        }
        station.tell(Command::Act(Action::Step(120)));
        station.frames(40);
        assert_eq!(station.tick(), tick + 125);
        station.tap(KeyCode::F5, "");
        station.frames(1);
        assert!(station.tick() > tick + 125);
    }

    #[test]
    fn the_keys_of_the_bench_leave_the_settings_alone() {
        let mut station = at(60, "bench-keys");
        let settings = |station: &Station| station.app.world().resource::<Settings>().clone();
        let before = settings(&station);
        for key in [KeyCode::F5, KeyCode::F6, KeyCode::F7] {
            station.tap(key, "");
        }
        assert_eq!(settings(&station), before);
    }

    #[test]
    fn speed_changes_how_many_ticks_run() {
        let mut station = at(60, "speed");
        station.tell(Command::Act(Action::Speed(0.5)));
        let tick = station.tick();
        station.frames(40);
        assert_eq!(station.tick() - tick, 40 * TICKS_PER_FRAME / 2);
        station.go_to(Screen::Lobby);
        let time = station.app.world().resource::<Time<Virtual>>();
        assert_eq!(time.relative_speed(), 1.0);
    }

    #[test]
    fn going_back_finds_the_same_race() {
        let mut station = at(400, "back");
        let (tick, there) = (station.tick(), station.fingerprint());
        station.frames(200);
        station.tell(Command::Act(Action::Pause));
        let (last, end) = (station.tick(), station.fingerprint());
        station.tell(Command::Act(Action::Seek(tick)));
        station.frames(1);
        assert_eq!(station.tick(), tick);
        assert_eq!(station.fingerprint(), there);
        assert_eq!(bench(&station).source(), Source::Recording);

        station.tell(Command::Act(Action::Watch));
        station.frames(300);
        assert_eq!(station.tick(), last, "stops at the end");
        assert_eq!(station.fingerprint(), end);
    }

    #[test]
    fn the_players_can_drive_from_the_past() {
        let mut station = at(600, "take-over");
        station.tell(Command::Act(Action::Seek(300)));
        station.ask("regler top_speed 20");
        assert!(station.last_reply().contains("rejoué"));
        station.tell(Command::Act(Action::TakeOver));
        assert_eq!(bench(&station).source(), Source::Players);
        station.frames(10);
        assert_eq!(station.tick(), station.recorded());
        assert!(station.tick() < 400);
    }

    #[test]
    fn values_change_at_the_next_tick_and_come_back() {
        let mut station = at(300, "tune");
        let usual = Tuning::default();
        let knob = &sim::KNOBS[0];
        let value = (knob.range.start() + knob.range.end()) / 2.0;
        let mut wanted = *usual;
        (knob.set)(&mut wanted, value);
        let wanted = Tuning::new(wanted).unwrap();
        assert_ne!(wanted, usual);
        let now = |s: &Station| *s.driving().race().tuning();

        assert!(!bench(&station).can_undo());
        station.tell(Command::Act(Action::TuneOne(knob, value)));
        assert!(bench(&station).can_undo());
        assert_eq!(bench(&station).values(station.driving()), wanted);
        station.frames(1);
        assert_eq!(now(&station), wanted);
        station.tell(Command::Act(Action::Untune));
        station.frames(1);
        assert_eq!(now(&station), usual);
        station.tell(Command::Act(Action::Untune));
        assert_eq!(station.last_reply(), "Rien à annuler.");
        station.tell(Command::Act(Action::Tune(wanted)));
        station.go_to(Screen::Lobby);
        station.go_to(Screen::Race);
        station.frames(2);
        assert_eq!(now(&station), wanted, "kept for the next race");
    }

    #[test]
    fn changes_by_hand_are_in_the_recording() {
        let mut station = at(500, "by-hand");
        station.tell(Command::Act(Action::Place {
            kart: 1,
            distance: 80.0,
        }));
        station.frames(1);
        let distance = |s: &Station, kart: usize| {
            let (_, kart) = s.driving().race().karts().nth(kart).unwrap();
            kart.progress().distance
        };
        assert!((distance(&station, 1) - 80.0).abs() < 3.0);
        station.tell(Command::Act(Action::Hold(1)));
        station.frames(1);
        let kart = station.driving().race().grid().karts().nth(1).unwrap();
        assert!(bench(&station).is_held(kart));
        let held = distance(&station, 1);
        station.frames(60);
        assert!((distance(&station, 1) - held).abs() < 0.5);
        station.tell(Command::Act(Action::Hold(1)));
        assert!(!bench(&station).is_held(kart));
        station.frames(60);
        assert!(distance(&station, 1) > held + 1.0);

        let report = station.report();
        let (ticks, fingerprint) = (station.tick(), station.fingerprint());
        let path = report.join("course.kart");
        station.tell(Command::Act(Action::Open(path)));
        assert!(station.last_reply().ends_with("rejoué à l'identique."));
        station.frames(ticks);
        assert_eq!(station.tick(), ticks);
        assert_eq!(station.fingerprint(), fingerprint);
    }

    #[test]
    fn a_grid_of_any_size_without_more_players() {
        let mut station = at(100, "grid");
        let grid = sim::GridSize::new(10).unwrap();
        station.tell(Command::Act(Action::Grid(grid)));
        station.frames(3);
        assert_eq!(station.driving().race().karts().count(), 10);
        assert!(station.tick() < 100);
    }

    #[test]
    fn a_file_that_is_no_recording_is_refused() {
        let mut station = at(100, "garbage");
        fs::create_dir_all(&station.folder).unwrap();
        let path = station.folder.join("notes.kart");
        fs::write(&path, "KART, but not really").unwrap();
        let tick = station.tick();
        station.tell(Command::Act(Action::Open(path)));
        assert!(station.last_reply().contains("notes.kart"));
        station.frames(1);
        assert!(station.tick() > tick, "the race goes on");
    }

    #[test]
    fn exported_values_note_what_changed() {
        let mut station = at(100, "export");
        station.ask("regler grip 4");
        station.frames(1);
        station.tell(Command::Act(Action::ExportTuning));
        assert!(station.last_reply().starts_with("Réglages enregistrés"));
        let reports = station.app.world().resource::<Folders>().reports();
        let folder = fs::read_dir(reports).unwrap().next().unwrap().unwrap();
        let text = fs::read_to_string(folder.path().join("reglages.toml")).unwrap();
        assert!(text.contains("grip = 4.0 # 20.0\n"));
        assert_eq!(text.matches('#').count(), 1);
        assert_eq!(text.lines().count(), sim::KNOBS.len());

        station.tell(Command::Act(Action::ResetTuning));
        station.frames(1);
        assert_eq!(*station.driving().race().tuning(), Tuning::default());
        station.tell(Command::Act(Action::Untune));
        station.frames(1);
        assert_eq!(station.driving().race().tuning().grip, 4.0);
    }

    #[test]
    fn bots_drive_on_once_a_race_is_changed() {
        let mut station = at(900, "bots");
        station.ask("regler grip 8");
        let distance = |station: &Station| -> f32 {
            let bots = station.driving().race().karts().skip(2);
            bots.map(|(_, bot)| bot.progress().distance).sum()
        };
        let before = distance(&station);
        station.frames(40);
        assert!(distance(&station) > before + 8.0 * 5.0);
    }

    #[test]
    fn the_track_can_be_read_again() {
        let mut station = at(200, "track");
        station.ask("regler grip 4");
        station.tell(Command::Act(Action::ReloadTrack));
        station.frames(3);
        assert!(station.tick() < 200);
        let race = station.driving().race();
        assert_eq!((race.karts().count(), race.tuning().grip), (10, 4.0));
    }

    #[test]
    fn a_race_leaves_its_room_once_it_is_changed() {
        for (i, line) in ["figer 1", "placer 1 60", "regler grip 4"]
            .iter()
            .enumerate()
        {
            let mut station = at(300, &format!("leaves-{i}"));
            assert!(station.driving().id().is_some());
            station.ask(line);
            station.frames(2);
            assert!(station.driving().id().is_none(), "{line}");
        }
    }

    #[tokio::test]
    async fn a_race_of_the_server_cannot_be_changed() {
        let mut station = at(300, "elsewhere");
        station.ask("regler grip 4");
        station.go_to(Screen::Lobby);
        station.race_online().await;
        assert!(station.driving().recording().is_none());
        station.tell(Command::Act(Action::Pause));
        assert!(station.last_reply().starts_with("Le serveur décide"));
        station.tell(Command::Act(Action::ExportTuning));
        assert!(station.last_reply().starts_with("Réglages enregistrés"));
        station.frames(3);
        assert!(station.driving().id().is_some());
        let race = *station.driving().race().tuning();
        assert_eq!(bench(&station).values(station.driving()), race);
        assert_eq!(race, Tuning::default());
    }

    #[test]
    fn what_cannot_be_done_is_said() {
        let mut station = Station::new("refusals");
        station.tell(Command::Act(Action::Pause));
        assert_eq!(station.last_reply(), "Aucune course n'est en cours.");
        station.race();
        station.tell(Command::Act(Action::Hold(10)));
        assert_eq!(station.last_reply(), "Il n'y a pas de kart 11.");
        station.tell(Command::Act(Action::Speed(100.0)));
        assert_eq!(station.last_reply(), "Vitesse × 4.");
        let missing = station.folder.join("absent.kart");
        station.tell(Command::Act(Action::Open(missing)));
        assert!(station.last_reply().contains("absent.kart"));
    }

    #[test]
    fn a_race_started_again_is_driven_by_the_players() {
        let mut station = at(300, "started-again");
        station.tell(Command::Act(Action::Seek(100)));
        station.go_to(Screen::Lobby);
        station.go_to(Screen::Race);
        station.frames(20);
        assert!(station.tick() > 30, "neither paused nor replayed");
        assert_eq!(station.tick(), station.recorded());
    }

    #[test]
    fn several_karts_are_placed_at_once() {
        let mut station = at(500, "places");
        station.tell(Command::Act(Action::Pause));
        let said = station.last_reply();
        for (kart, distance) in [(0, 50.0), (1, 90.0), (0, 120.0)] {
            station.tell(Command::Act(Action::Place { kart, distance }));
        }
        assert_eq!(station.last_reply(), "Kart 1 posé à 120 m.");
        assert_ne!(station.last_reply(), said);
        let replies = station.app.world().resource::<Replies>();
        assert!(replies.iter().all(|line| !line.is_empty()));
        station.tell(Command::Act(Action::Step(1)));
        station.frames(1);
        let race = station.driving().race();
        let places = race.karts().map(|(_, kart)| kart.progress().distance);
        for (place, wanted) in places.zip([120.0, 90.0]) {
            assert!((place - wanted).abs() < 1.0, "{place} for {wanted}");
        }
    }

    #[test]
    fn a_huge_file_is_not_read() {
        let mut station = at(10, "huge");
        fs::create_dir_all(&station.folder).unwrap();
        let path = station.folder.join("huge.kart");
        fs::File::create(&path)
            .unwrap()
            .set_len(MOST_BYTES + 1)
            .unwrap();
        station.tell(Command::Act(Action::Open(path)));
        assert!(station.last_reply().ends_with("fichier trop grand"));
    }
}
