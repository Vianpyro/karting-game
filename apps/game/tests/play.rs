//! Plays without a window, through the same keys and buttons as a player.

#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use bevy::ecs::system::RunSystemOnce;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::{ButtonState, InputPlugin};
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use game::devices::{Acceleration, Device, Half};
use game::lobby::CodeField;
use game::phones::{self, Phones};
use game::players::{LocalPlayer, LocalPlayers, Looking};
use game::race::{Driving, Inputs};
use game::settings::{self, Settings};
use game::table::{Server, Standing, Table};
use game::texts::Language;
use game::{Screen, lobby, race};
use input::{Button, Pedal};
use net::testing::{FakePhone, open_far_station, open_station, serve_on, start_server};
use protocol::invitation::{EntryRefusal, RoomCode};
use protocol::pairing::{PhoneKey, Seat, Token};
use protocol::room::StageView;

const TICK: Duration = Duration::from_nanos(8_333_333);

/// How many times a station went to the race.
#[derive(Default, Resource)]
struct Entered(usize);

struct Station(App);

impl Station {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            StatesPlugin,
            InputPlugin,
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            25,
        )))
        .init_state::<Screen>()
        .insert_resource(Settings::in_language(Language::French))
        .init_asset::<Font>()
        .init_asset::<Image>()
        .add_plugins((
            settings::plugin,
            phones::plugin,
            race::plugin,
            lobby::plugin,
        ));
        app.update();
        Self(app)
    }

    fn press(&mut self, key: KeyCode) -> &mut Self {
        self.0
            .world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        // The input plugin forgets fresh presses at the start of a frame.
        self.0.world_mut().run_schedule(Update);
        self.0.update();
        self
    }

    fn release(&mut self, key: KeyCode) -> &mut Self {
        self.0
            .world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(key);
        self
    }

    fn tap(&mut self, key: KeyCode) -> &mut Self {
        self.press(key).release(key)
    }

    fn gamepad(&mut self) -> Entity {
        self.0.world_mut().spawn(Gamepad::default()).id()
    }

    fn hold(&mut self, pad: Entity, button: GamepadButton) -> &mut Self {
        let mut entity = self.0.world_mut().entity_mut(pad);
        if let Some(mut pad) = entity.get_mut::<Gamepad>() {
            pad.digital_mut().press(button);
            pad.analog_mut().set(button, 1.0);
        }
        self.0.world_mut().run_schedule(Update);
        self.0.update();
        self
    }

    /// Lets go of every button, then presses this one.
    fn click(&mut self, pad: Entity, button: GamepadButton) -> &mut Self {
        if let Some(mut pad) = self.0.world_mut().entity_mut(pad).get_mut::<Gamepad>() {
            *pad = Gamepad::default();
        }
        self.hold(pad, button)
    }

    fn wait(&mut self, seconds: f32) -> &mut Self {
        for _ in 0..(seconds * 40.0) as u32 {
            self.0.update();
        }
        self
    }

    fn devices(&self) -> Vec<Device> {
        let players = self.0.world().resource::<LocalPlayers>();
        let held = players.iter().filter_map(|p| match p {
            LocalPlayer::Holding { device, .. } => Some(*device),
            LocalPlayer::Phone(_) => None,
        });
        held.collect()
    }

    fn screen(&self) -> Screen {
        *self.0.world().resource::<State<Screen>>().get()
    }

    /// Of the players whose device answers.
    fn inputs(&self) -> Vec<input::DriveInput> {
        let inputs = &self.0.world().resource::<Inputs>().0;
        inputs.iter().copied().flatten().collect()
    }

    /// Whether each of the first players asks for the standings.
    fn looking<const N: usize>(&mut self) -> [Button; N] {
        let ask = |looking: Looking| std::array::from_fn(|i| looking.standings(i));
        self.0.world_mut().run_system_once(ask).unwrap()
    }

    fn finish_time(&self) -> Option<f32> {
        let race = self.driving().race();
        race.karts().next().and_then(|(_, kart)| race.time_of(kart))
    }

    /// One frame with the left or right key held to follow the road.
    fn steer_along(&mut self) {
        let race = self.driving().race();
        let Some((_, kart)) = race.karts().next() else {
            return;
        };
        let aim = race.track().at(kart.progress().distance + 9.0).position - kart.body().position;
        let facing = kart.body().facing();
        let across = facing.x * aim.z - facing.z * aim.x;
        self.release(KeyCode::KeyA).release(KeyCode::KeyD);
        let mut keys = self.0.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        if across < -0.5 {
            keys.press(KeyCode::KeyA);
        } else if across > 0.5 {
            keys.press(KeyCode::KeyD);
        }
        self.0.update();
    }

    fn tick_length(&self) -> Duration {
        self.0.world().resource::<Time<Fixed>>().timestep()
    }

    fn table(&self) -> &Table {
        self.0.world().resource()
    }

    /// Whether the screen shows this line.
    fn shows(&mut self, line: &str) -> bool {
        self.0.update();
        let world = self.0.world_mut();
        let mut texts = world.query::<&Text>();
        texts.iter(world).any(|text| text.0 == line)
    }

    fn field(&self) -> &CodeField {
        self.0.world().resource()
    }

    fn write(&mut self, key: Key) -> &mut Self {
        self.0.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::F24,
            logical_key: key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        self.0.update();
        self
    }

    fn write_code(&mut self, code: &str) -> &mut Self {
        self.tap(KeyCode::F4);
        for letter in code.chars() {
            self.write(Key::Character(letter.to_string().into()));
        }
        self.write(Key::Enter)
    }

    /// Runs in real time, as a server does, until this is so.
    async fn play_until(stations: &mut [&mut Self], what: &str, so: impl Fn(&[&mut Self]) -> bool) {
        let started = Instant::now();
        while !so(stations) {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "no sign of {what}"
            );
            for station in &mut *stations {
                station.0.update();
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    fn driving(&self) -> &Driving {
        self.0.world().resource::<Driving>()
    }
}

const LEFT: Device = Device::Keyboard(Half::Left);
const RIGHT: Device = Device::Keyboard(Half::Right);

#[test]
fn the_drift_button_joins_then_leaves() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    assert_eq!(station.devices(), [LEFT, RIGHT]);
    station.tap(KeyCode::Space);
    assert_eq!(station.devices(), [RIGHT]);

    let pad = station.gamepad();
    station.hold(pad, GamepadButton::RightTrigger);
    assert_eq!(station.devices(), [RIGHT, Device::Gamepad(pad)]);
}

#[test]
fn one_press_starts_a_race_for_who_presses() {
    let mut station = Station::new();
    station.tap(KeyCode::Enter);
    assert_eq!(station.screen(), Screen::Race);
    assert_eq!(station.devices(), [LEFT]);

    for (key, half) in [
        (KeyCode::ArrowDown, RIGHT),
        (KeyCode::KeyA, LEFT),
        (KeyCode::ControlRight, RIGHT),
    ] {
        let mut station = Station::new();
        station.tap(key).tap(KeyCode::Enter);
        assert_eq!(station.screen(), Screen::Race);
        assert_eq!(station.devices(), [half], "after {key:?}");
    }

    let mut station = Station::new();
    let other = station.gamepad();
    let pad = station.gamepad();
    station.hold(pad, GamepadButton::Start);
    assert_eq!(station.screen(), Screen::Race);
    assert_eq!(station.devices(), [Device::Gamepad(pad)]);
    assert_ne!(pad, other);
}

#[test]
fn starting_adds_nobody_to_those_who_joined() {
    let mut station = Station::new();
    station.tap(KeyCode::ShiftRight).tap(KeyCode::KeyA);
    let pad = station.gamepad();
    station.hold(pad, GamepadButton::Start);
    assert_eq!(station.screen(), Screen::Race);
    assert_eq!(station.devices(), [RIGHT]);
}

#[test]
fn a_station_holds_at_most_ten_players() {
    let mut players = LocalPlayers::default();
    assert!(players.is_empty());
    for index in 0..12 {
        let pad = Entity::from_raw_u32(index).unwrap_or(Entity::PLACEHOLDER);
        players.toggle(Device::Gamepad(pad));
    }
    assert_eq!(players.iter().count(), 10);
}

#[test]
fn two_halves_of_a_keyboard_drive_two_karts() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    station.tap(KeyCode::ControlRight).tap(KeyCode::Enter);
    assert_eq!(station.screen(), Screen::Race);
    let modes: Vec<_> = station
        .0
        .world()
        .resource::<LocalPlayers>()
        .iter()
        .filter_map(|p| match p {
            LocalPlayer::Holding { acceleration, .. } => Some(*acceleration),
            LocalPlayer::Phone(_) => None,
        })
        .collect();
    assert_eq!(modes, [Acceleration::Automatic, Acceleration::Manual]);

    station.press(KeyCode::KeyA).press(KeyCode::ShiftRight);
    let [left, right] = station.inputs()[..] else {
        panic!("one input per kart");
    };
    assert_eq!((left.steer.get(), left.pedal), (-1.0, Pedal::Accelerate));
    assert_eq!((right.steer.get(), right.pedal), (0.0, Pedal::Coast));
    assert_eq!((left.drift, right.drift), (Button::Up, Button::Down));

    station.press(KeyCode::KeyS).press(KeyCode::ArrowUp);
    station.press(KeyCode::ArrowRight).press(KeyCode::KeyD);
    let [left, right] = station.inputs()[..] else {
        panic!("one input per kart");
    };
    assert_eq!((left.steer.get(), left.pedal), (0.0, Pedal::Brake));
    assert_eq!((right.steer.get(), right.pedal), (1.0, Pedal::Accelerate));
}

#[test]
fn a_gamepad_drives_and_may_be_unplugged() {
    let mut station = Station::new();
    let pad = station.gamepad();
    station.hold(pad, GamepadButton::LeftTrigger);
    station.tap(KeyCode::Enter);
    station.hold(pad, GamepadButton::DPadRight);
    let input = station.inputs()[0];
    assert_eq!((input.steer.get(), input.pedal), (1.0, Pedal::Accelerate));
    assert_eq!(input.drift, Button::Down);
    station.hold(pad, GamepadButton::East);
    assert_eq!(station.inputs()[0].pedal, Pedal::Brake);

    station.0.world_mut().entity_mut(pad).remove::<Gamepad>();
    station.wait(0.1);
    assert!(station.inputs().is_empty());
}

#[test]
fn a_race_runs_in_real_time_and_can_be_left() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::Enter);
    let before = station.driving().race().clock();
    station.wait(5.0);
    let after = station.driving().race().clock();
    assert!((after - before - 5.0).abs() < 0.05, "{before} {after}");
    assert!(
        station
            .driving()
            .race()
            .karts()
            .all(|(_, k)| k.body().speed() > 5.0)
    );

    station.tap(KeyCode::Escape);
    assert_eq!(station.screen(), Screen::Lobby);
    station.wait(0.1);
    assert!(!station.0.world().contains_resource::<Driving>());
    assert_eq!(station.devices(), [LEFT]);
}

#[test]
fn the_picture_moves_between_two_ticks() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::Enter).wait(5.0);
    let along = |t: f32| {
        let driving = station.driving();
        let from = driving.between(0.0).first().map(|(.., body)| body.position);
        let at = driving.between(t).first().map(|(.., body)| body.position);
        from.zip(at).map(|(a, b)| a.distance(b)).unwrap_or(f32::NAN)
    };
    assert!(along(1.0) > 0.05);
    assert!((along(0.5) - along(1.0) / 2.0).abs() < 1e-3);
}

#[test]
fn the_picture_turns_between_two_ticks() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::Enter).wait(4.0);
    station.press(KeyCode::KeyD).wait(0.5);
    let heading = |t: f32| {
        let bodies = station.driving().between(t);
        bodies.first().map_or(f32::NAN, |(.., body)| body.heading)
    };
    let (from, to) = (heading(0.0), heading(1.0));
    assert!(to - from > 0.005 && to - from < 0.02, "{from} {to}");
    let mut karts = station.driving().race().karts();
    let first = karts.next().unwrap().1;
    assert!((first.body().heading - to).abs() < 1e-5);
    assert!((heading(0.25) - from - (to - from) / 4.0).abs() < 1e-5);
}

#[test]
fn a_gamepad_alone_opens_and_leaves_a_race() {
    let mut station = Station::new();
    let pad = station.gamepad();
    station.click(pad, GamepadButton::LeftTrigger);
    station.click(pad, GamepadButton::North);
    station.click(pad, GamepadButton::Start);
    assert_eq!(station.screen(), Screen::Race);
    station.wait(0.1);
    assert_eq!(station.inputs()[0].pedal, Pedal::Coast);
    station.click(pad, GamepadButton::RightTrigger2);
    assert_eq!(station.inputs()[0].pedal, Pedal::Accelerate);
    station.click(pad, GamepadButton::Select);
    assert_eq!(station.screen(), Screen::Lobby);
}

#[test]
fn each_player_asks_for_the_standings_on_their_own_device() {
    use Button::{Down, Up};
    let mut station = Station::new();
    let pad = station.gamepad();
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    station.click(pad, GamepadButton::LeftTrigger);
    station.tap(KeyCode::Enter).wait(0.1);
    // Lets go of the drift.
    station.click(pad, GamepadButton::West).wait(0.1);
    assert_eq!(station.looking(), [Up; 4]);
    let before = station.inputs();
    station.press(KeyCode::KeyE);
    assert_eq!(station.looking(), [Down, Up, Up, Up]);
    station.release(KeyCode::KeyE).press(KeyCode::ControlRight);
    assert_eq!(station.looking(), [Up, Down, Up, Up]);
    station.release(KeyCode::ControlRight);
    station.click(pad, GamepadButton::North);
    assert_eq!(station.looking(), [Up, Up, Down, Up]);
    assert_eq!(station.inputs(), before, "nothing is asked of the karts");
    station.0.world_mut().despawn(pad);
    assert_eq!(station.looking(), [Up; 4]);
}

#[test]
fn ten_frames_per_second_keep_the_race_in_real_time() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::Enter);
    station
        .0
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )));
    station.0.update();
    let before = station.driving().race().tick().count();
    (0..10).for_each(|_| station.0.update());
    assert_eq!(station.driving().race().tick().count() - before, 120);
}

#[test]
fn a_long_frame_slows_the_race_instead_of_skipping_it() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::Enter).wait(0.5);
    let before = station.driving().race().clock();
    station
        .0
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(2)));
    station.0.update();
    let ticks = (station.driving().race().clock() - before) * 120.0;
    assert!((14.0..=16.0).contains(&ticks.round()), "{ticks}");
}

#[test]
fn start_opens_a_new_race_only_when_everyone_has_finished() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::Enter).wait(4.0);
    station.tap(KeyCode::Enter);
    assert!(station.driving().race().clock() > 0.9, "not over");

    while station.finish_time().is_none() {
        station.steer_along();
        assert!(station.driving().race().clock() < 200.0);
    }
    station.tap(KeyCode::Enter);
    assert!(station.driving().race().clock() < -2.8);
    assert_eq!(station.screen(), Screen::Race);
}

const ANNE: PhoneKey = PhoneKey::new([1; 16]);
const BRUNO: PhoneKey = PhoneKey::new([2; 16]);

#[test]
fn phones_play_while_connected_and_at_most_ten() {
    let mut players = LocalPlayers::default();
    players.toggle(LEFT);
    players.follow_phones(&[ANNE, BRUNO]);
    players.follow_phones(&[BRUNO]);
    let holding = LocalPlayer::Holding {
        device: LEFT,
        acceleration: Acceleration::Automatic,
    };
    let now: Vec<_> = players.iter().copied().collect();
    assert_eq!(now, [holding, LocalPlayer::Phone(BRUNO)]);
    assert_eq!(players.seat(ANNE, 0..10), Seat::Waiting);
    assert!(matches!(
        players.seat(BRUNO, 0..10),
        Seat::Playing { number: 2, .. }
    ));

    let crowd: Vec<_> = (1..=12).map(|i| PhoneKey::new([i; 16])).collect();
    players.follow_phones(&crowd);
    assert_eq!(players.iter().count(), 10);
    assert_eq!(players.seat(crowd[11], 0..10), Seat::Waiting);
}

/// The phones run in real time, and the game as fast as it can.
async fn with_phones() -> (Station, String, Token) {
    let server = start_server().await;
    let (phones, token) = open_station(&server).await;
    let mut station = Station::new();
    station.0.insert_resource(Phones(phones));
    (station, server, token)
}

const MOMENT: Duration = Duration::from_millis(100);

#[tokio::test]
async fn the_lobby_tells_which_phones_go_through_the_server() {
    let server = start_server().await;
    let (phones, token) = open_far_station(&server).await;
    let mut station = Station::new();
    station.0.insert_resource(Phones(phones));
    let mut phone = FakePhone::join(&server, token, ANNE).await;
    phone.open().await;
    phone.send(1, 0);
    phone.run(MOMENT).await;
    station.wait(0.1);
    assert!(station.shows("1   téléphone, par le serveur"));
}

#[tokio::test]
async fn a_phone_drives_its_kart() {
    let (mut station, server, token) = with_phones().await;
    let mut phone = FakePhone::join(&server, token, ANNE).await;
    phone.open().await;
    phone.run(MOMENT).await;
    station.wait(0.1);
    station.tap(KeyCode::Space).tap(KeyCode::Enter);
    assert_eq!(station.screen(), Screen::Race);
    phone.send(1, 0);
    phone.run(MOMENT).await;
    station.wait(0.1);
    let steers: Vec<_> = station.inputs().iter().map(|i| i.steer.get()).collect();
    assert_eq!(steers, [1.0, 0.0]);
    assert_eq!(station.looking(), [Button::Down, Button::Up]);
    assert!(matches!(
        phone.seats.last(),
        Some(Seat::Playing { number: 1, .. })
    ));
}

#[tokio::test]
async fn a_phone_that_comes_during_a_race_waits_for_the_next_one() {
    let (mut station, server, token) = with_phones().await;
    station.tap(KeyCode::Space).tap(KeyCode::Enter);
    let mut phone = FakePhone::join(&server, token, ANNE).await;
    phone.open().await;
    phone.run(MOMENT).await;
    station.wait(0.1);
    phone.run(MOMENT).await;
    assert_eq!(station.inputs().len(), 1);
    assert_eq!(phone.seats, [Seat::Waiting]);
    let race = phone.standings.last().unwrap();
    let mut numbers: Vec<_> = race.lines.iter().map(|line| line.number).collect();
    assert_eq!(numbers[0], 1);
    assert_eq!(
        race.lines[0].color,
        [253, 221, 4],
        "the yellow of the first kart"
    );
    numbers.sort_unstable();
    assert_eq!(numbers, Vec::from_iter(1..=10));
    assert!(race.lines.iter().all(|line| line.time.is_none()));

    station.tap(KeyCode::Escape).wait(0.2);
    phone.run(MOMENT).await;
    assert_eq!(phone.standings.last().unwrap().lines, []);
    assert!(matches!(
        phone.seats.last(),
        Some(Seat::Playing { number: 2, .. })
    ));
}

#[test]
fn a_race_at_home_is_never_corrected() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    station.tap(KeyCode::Enter);
    let before = station.driving().tick();
    for frame in 0..400 {
        if frame % 50 == 0 {
            station.press(KeyCode::KeyA).release(KeyCode::KeyD);
        } else if frame % 50 == 25 {
            station.press(KeyCode::KeyD).release(KeyCode::KeyA);
        }
        station.0.update();
        let driving = station.driving();
        assert!(!driving.is_waiting());
        for (_, kart, shown) in driving.between(1.0) {
            assert_eq!(shown, *kart.body());
        }
    }
    let driving = station.driving();
    assert!(driving.tick() > before + 1000);
    let karts = driving.race().karts().map(|(id, _)| id);
    let steers: Vec<_> = karts.map(|id| driving.asked(id).unwrap().steer).collect();
    assert!(steers[0] != Default::default() && steers[1] == Default::default());
    let recording = driving.recording().unwrap().clone();
    assert_eq!(recording.len(), driving.tick());
    let (mut again, divergence) = replay::Timeline::open(recording);
    assert_eq!(divergence, None);
    again.seek(usize::MAX);
    assert_eq!(again.race().fingerprint(), driving.race().fingerprint());
}

async fn online() -> [Station; 2] {
    let server = start_server().await;
    [(); 2].map(|()| {
        let mut station = Station::new();
        station.0.insert_resource(Server(server.clone()));
        station
    })
}

async fn open_room(station: &mut Station) -> RoomCode {
    station.tap(KeyCode::F2);
    assert_ne!(station.table().standing(), Standing::Home);
    let open = |s: &[&mut Station]| matches!(s[0].table().standing(), Standing::In(_));
    Station::play_until(&mut [station], "the room", open).await;
    let view = station.table().standing();
    let code = if let Standing::In(code) = view {
        Some(code)
    } else {
        None
    };
    code.unwrap()
}

fn stations(station: &Station) -> &[u8] {
    station.table().view().map_or(&[], |view| &view.stations)
}

#[tokio::test]
async fn only_the_first_screen_of_a_room_plays_by_starting() {
    let [mut tv, mut computer] = online().await;
    let code = open_room(&mut tv).await;
    computer.write_code(&code.to_string());
    let mut both = [&mut tv, &mut computer];
    let together = |s: &[&mut Station]| s.iter().all(|s| stations(s).len() == 2);
    Station::play_until(&mut both, "both in the room", together).await;
    both[1].tap(KeyCode::Enter);
    assert_eq!(both[1].devices(), []);
    both[0].tap(KeyCode::Enter);
    let racing = |s: &[&mut Station]| s[0].screen() == Screen::Race;
    Station::play_until(&mut both, "the race", racing).await;
    assert_eq!(both[0].devices(), [LEFT]);
}

#[tokio::test]
async fn a_split_screen_and_another_computer_race_together() {
    let [mut tv, mut computer] = online().await;
    tv.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    let code = open_room(&mut tv).await;
    computer.tap(KeyCode::Space);
    let typed = code.to_string().to_lowercase();
    computer.write_code(&typed);
    assert_eq!(*computer.field(), CodeField::Closed);
    let mut both = [&mut tv, &mut computer];
    let together = |s: &[&mut Station]| s.iter().all(|s| stations(s) == [2, 1]);
    Station::play_until(&mut both, "both in the room", together).await;
    assert!(both[0].table().is_host() && !both[1].table().is_host());
    assert_eq!(both[1].table().places(), 2..10);
    assert!(both[0].shows(&format!("Salon {code} : vous lancez la course")));
    let waits = format!("Salon {code} : le premier écran du salon lance la course");
    assert!(both[1].shows(&waits));
    assert!(both[0].shows("3   sur un autre écran") && !both[0].shows("4   sur un autre écran"));
    assert!(both[1].shows("1   sur un autre écran") && both[1].shows("2   sur un autre écran"));
    assert!(both[1].shows("3   clavier, moitié gauche, accélération automatique"));
    assert!(!both[1].shows("4   sur un autre écran"));

    both[1].tap(KeyCode::Enter);
    assert_eq!(both[1].screen(), Screen::Lobby, "only the first decides");
    both[1].0.init_resource::<Entered>();
    both[1]
        .0
        .add_systems(OnEnter(Screen::Race), |mut entered: ResMut<Entered>| {
            entered.0 += 1
        });
    both[0].tap(KeyCode::Enter);
    let racing = |s: &[&mut Station]| s.iter().all(|s| s.screen() == Screen::Race);
    Station::play_until(&mut both, "the race", racing).await;
    let changed = |s: &[&mut Station]| s.iter().all(|s| s.tick_length() != TICK);
    Station::play_until(&mut both, "another pace", changed).await;
    for station in &both {
        assert!(station.tick_length() < TICK, "it starts late, and hurries");
    }
    assert_eq!(both.each_ref().map(|s| s.driving().views()), [0..2, 2..3]);
    assert!(both[0].driving().recording().is_none());
    let gone = |s: &[&mut Station]| {
        let moving = |s: &Station| s.driving().race().clock() > 1.5;
        s.iter().all(|s| moving(s))
    };
    Station::play_until(&mut both, "the start", gone).await;
    for station in &both {
        let mut karts = station.driving().race().karts();
        assert!(karts.all(|(_, kart)| kart.body().speed() > 5.0));
        assert!(!station.driving().is_waiting());
    }

    both[0].tap(KeyCode::Escape);
    let lobby = |s: &[&mut Station]| s.iter().all(|s| s.screen() == Screen::Lobby);
    Station::play_until(&mut both, "the lobby", lobby).await;
    assert_eq!(both[1].0.world().resource::<Entered>().0, 1);
    assert_eq!(both[1].tick_length(), TICK);
    both[1].tap(KeyCode::Escape);
    assert_eq!(both[1].table().standing(), Standing::Home);
    let alone = |s: &[&mut Station]| stations(s[0]) == [2];
    Station::play_until(&mut both, "the computer to leave", alone).await;
    assert_eq!(both[0].screen(), Screen::Lobby, "it does not go back");

    both[1].tap(KeyCode::Enter);
    assert_eq!(both[1].driving().views(), 0..1, "home again");
}

#[tokio::test]
async fn leaving_a_race_of_another_station_goes_home() {
    let [mut host, mut guest] = online().await;
    host.tap(KeyCode::Space);
    let code = open_room(&mut host).await;
    guest.tap(KeyCode::Space).write_code(&code.to_string());
    let mut both = [&mut host, &mut guest];
    let together = |s: &[&mut Station]| s.iter().all(|s| stations(s) == [1, 1]);
    Station::play_until(&mut both, "both in the room", together).await;
    both[1].tap(KeyCode::ArrowDown);
    both[0].tap(KeyCode::ArrowDown);
    let smaller = |s: &[&mut Station]| s.iter().all(|s| karts(s) == Some(9));
    Station::play_until(&mut both, "one kart less", smaller).await;
    assert!(both[0].shows("9 karts, dont 7 bots. Haut et bas pour changer"));
    assert!(both[1].shows("9 karts, dont 7 bots"));
    both[0].tap(KeyCode::Enter);
    let racing = |s: &[&mut Station]| s.iter().all(|s| s.screen() == Screen::Race);
    Station::play_until(&mut both, "the race", racing).await;
    both[1].tap(KeyCode::Escape).wait(0.1);
    assert_eq!(both[1].screen(), Screen::Lobby);
    assert_eq!(both[1].table().standing(), Standing::Home);
    assert_eq!(both[0].screen(), Screen::Race);
}

#[tokio::test]
async fn a_code_is_typed_corrected_and_refused() {
    let [mut station, _] = online().await;
    station.write_code("nope");
    assert_eq!(*station.field(), CodeField::Wrong);
    assert!(station.shows("Ce n'est pas un code de salon. F4 pour recommencer"));
    station.tap(KeyCode::Escape);
    assert_eq!(*station.field(), CodeField::Closed);

    station
        .tap(KeyCode::F4)
        .tap(KeyCode::Space)
        .tap(KeyCode::Enter);
    assert!(
        station.devices().is_empty(),
        "the keys write, and do not play"
    );
    for letter in ["a", "b"] {
        station.write(Key::Character(letter.into()));
    }
    station.write(Key::Backspace);
    assert_eq!(*station.field(), CodeField::Typing("a".into()));
    assert!(station.shows("Code du salon : A_"));
    station.write(Key::Character("0123456789abcdef".into()));
    assert_eq!(*station.field(), CodeField::Typing("a0123456789a".into()));
    station.write(Key::Escape);
    assert_eq!(*station.field(), CodeField::Closed);

    station.write_code("0000-0000");
    let refused = |s: &[&mut Station]| {
        s[0].table().standing() == Standing::Refused(EntryRefusal::UnknownRoom)
    };
    Station::play_until(&mut [&mut station], "the refusal", refused).await;
    assert!(station.shows("Aucun salon n'a ce code. Échap pour revenir"));
    station.tap(KeyCode::Escape);
    assert_eq!(station.table().standing(), Standing::Home);
}

#[tokio::test]
async fn who_arrives_during_a_race_plays_the_next_one() {
    let [mut host, mut late] = online().await;
    host.tap(KeyCode::Space);
    assert!(!host.0.world().resource::<LocalPlayers>().is_empty());
    let code = open_room(&mut host).await;
    host.tap(KeyCode::Enter);
    late.tap(KeyCode::Space).write_code(&code.to_string());
    let mut both = [&mut host, &mut late];
    let there = |s: &[&mut Station]| s[0].screen() == Screen::Race && stations(s[1]) == [1, 1];
    Station::play_until(&mut both, "the late station", there).await;
    assert_eq!(both[1].screen(), Screen::Lobby);
    let waits = format!("Salon {code} : une course est en cours, vous jouerez la prochaine");
    assert!(both[1].shows(&waits));

    both[0].tap(KeyCode::Escape);
    let over = |s: &[&mut Station]| {
        s.iter().all(|s| {
            s.table()
                .view()
                .is_some_and(|v| v.stage == StageView::Lobby)
        })
    };
    Station::play_until(&mut both, "the end of the race", over).await;
    both[0].tap(KeyCode::Enter);
    let racing = |s: &[&mut Station]| s.iter().all(|s| s.screen() == Screen::Race);
    Station::play_until(&mut both, "the next race", racing).await;
    assert_eq!(both[1].driving().views(), 1..2);
}

#[tokio::test]
async fn a_race_waits_for_a_server_that_is_gone() {
    let (server, stop) = serve_on("127.0.0.1:0".parse().unwrap());
    let mut station = Station::new();
    station.0.insert_resource(Server(server));
    station.tap(KeyCode::Space);
    open_room(&mut station).await;
    station.tap(KeyCode::Enter);
    let racing = |s: &[&mut Station]| s[0].screen() == Screen::Race && s[0].driving().tick() > 60;
    Station::play_until(&mut [&mut station], "the race", racing).await;
    assert!(!station.driving().is_waiting());

    drop(stop);
    let waiting = |s: &[&mut Station]| s[0].driving().is_waiting();
    Station::play_until(&mut [&mut station], "the cut", waiting).await;
    let tick = station.driving().tick();
    station.wait(1.0);
    assert_eq!(station.driving().tick(), tick);
    assert_eq!(station.screen(), Screen::Race);
    station.tap(KeyCode::Escape).tap(KeyCode::Escape);
    assert_eq!(station.table().standing(), Standing::Home);
}

#[test]
fn rooms_need_a_server() {
    let mut station = Station::new();
    station.tap(KeyCode::F2).tap(KeyCode::F4);
    assert_eq!(station.table().standing(), Standing::Home);
    assert_eq!(*station.field(), CodeField::Closed);
}

#[test]
fn the_lobby_is_written_again_in_another_language() {
    let mut station = Station::new();
    station.tap(KeyCode::Space);
    assert!(station.shows("Appuyez sur votre touche de dérapage pour jouer"));
    assert!(station.shows("1   clavier, moitié gauche, accélération automatique"));
    station.tap(KeyCode::F9);
    assert!(station.shows("Press your drift button to play"));
    assert!(station.shows("1   keyboard, left half, automatic acceleration"));
    assert!(!station.shows("Appuyez sur votre touche de dérapage pour jouer"));
    station.tap(KeyCode::F9);
    assert!(station.shows("Appuyez sur votre touche de dérapage pour jouer"));
    assert!(!station.shows("Press your drift button to play"));
}

fn karts(station: &Station) -> Option<usize> {
    station.table().view().map(|view| view.grid.get())
}

#[test]
fn the_size_of_the_grid_is_chosen_in_the_lobby() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    assert!(station.shows("10 karts, dont 8 bots. Haut et bas pour changer"));
    station.tap(KeyCode::ArrowUp);
    assert_eq!(karts(&station), Some(10), "a grid holds no more");
    for _ in 0..7 {
        station.tap(KeyCode::ArrowDown);
    }
    assert!(station.shows("3 karts, dont 1 bot. Haut et bas pour changer"));
    station.tap(KeyCode::ArrowDown).tap(KeyCode::ArrowDown);
    assert!(station.shows("2 karts. Haut et bas pour changer"));
    let pad = station.gamepad();
    station.click(pad, GamepadButton::DPadUp);
    assert_eq!(
        karts(&station),
        Some(3),
        "nothing was kept below the players"
    );
    station.click(pad, GamepadButton::DPadDown);
    assert_eq!(karts(&station), Some(2));
    station.tap(KeyCode::Enter);
    assert_eq!(station.driving().race().karts().count(), 2);
}
