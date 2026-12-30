//! Plays without a window, through the same keys and buttons as a player.

#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use bevy::ecs::system::RunSystemOnce;
use bevy::input::gamepad::{RawGamepadButtonChangedEvent, RawGamepadEvent};
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::input::{ButtonState, InputPlugin};
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PrimaryWindow, WindowCloseRequested};
use game::devices::{Device, DrivingMode, Half};
use game::lobby::{Answer, Entrance, Front, Tile};
use game::phones::{self, Phones};
use game::players::{Control, LocalPlayers, Looking};
use game::race::{Driving, Inputs};
use game::settings::{self, Settings};
use game::table::{Chance, Server, Standing, Table};
use game::texts::Language;
use game::{Screen, lobby, race, spectate};
use input::{Button, Pedal};
use net::testing::{FakePhone, open_far_station, open_station, serve_on, start_server};
use protocol::invitation::{EntryRefusal, RoomCode};
use protocol::pairing::{Ask, PhoneKey, Seat, Token};
use protocol::room::StageView;
use sim::{Governance, Kart, Readiness, Stance, Vehicle, Wish};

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
        .insert_resource(Chance(1))
        .init_state::<Screen>()
        .insert_resource(Settings::in_language(Language::French))
        .init_asset::<Font>()
        .init_asset::<Image>()
        .add_plugins((
            settings::plugin,
            phones::plugin,
            race::plugin,
            spectate::plugin,
            lobby::plugin,
        ));
        app.update();
        Self(app)
    }

    fn tell(&mut self, key_code: KeyCode, logical_key: Key, state: ButtonState) {
        self.0.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key,
            state,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }

    /// The second frame shows what the first one asked for.
    fn press(&mut self, key: KeyCode) -> &mut Self {
        self.tell(key, printed(key), ButtonState::Pressed);
        self.0.update();
        self.0.update();
        self
    }

    fn release(&mut self, key: KeyCode) -> &mut Self {
        self.tell(key, printed(key), ButtonState::Released);
        self
    }

    fn tap(&mut self, key: KeyCode) -> &mut Self {
        self.press(key).release(key)
    }

    fn gamepad(&mut self) -> Entity {
        self.0.world_mut().spawn(Gamepad::default()).id()
    }

    fn push(&mut self, pad: Entity, button: GamepadButton, value: f32) {
        let change = RawGamepadButtonChangedEvent::new(pad, button, value);
        let change = RawGamepadEvent::Button(change);
        self.0.world_mut().write_message(change);
    }

    fn hold(&mut self, pad: Entity, button: GamepadButton) -> &mut Self {
        self.push(pad, button, 1.0);
        self.0.update();
        self.0.update();
        self
    }

    /// Lets go of every button, then presses this one.
    fn click(&mut self, pad: Entity, button: GamepadButton) -> &mut Self {
        let gamepad = self.0.world().entity(pad).get::<Gamepad>();
        let held: Vec<_> = gamepad.map_or(vec![], |pad| pad.get_pressed().copied().collect());
        for button in held {
            self.push(pad, button, 0.0);
        }
        self.0.update();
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
        let held = players.iter().filter_map(|p| match p.control {
            Control::Holding { device, .. } => Some(device),
            Control::Phone(_) => None,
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
        for (key, is_held) in [
            (KeyCode::KeyA, across < -0.5),
            (KeyCode::KeyD, across > 0.5),
        ] {
            let state = match is_held {
                true => ButtonState::Pressed,
                false => ButtonState::Released,
            };
            self.tell(key, printed(key), state);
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

    fn count(&mut self, line: &str) -> usize {
        self.0.update();
        let world = self.0.world_mut();
        let mut texts = world.query::<&Text>();
        texts.iter(world).filter(|text| text.0 == line).count()
    }

    fn karts(&mut self, more: &str) -> &mut Self {
        self.write(Key::Character(more.into()))
    }

    /// By the tile that shows the room.
    /// Right along the band of tracks, then past its Ready cell, to the room tile.
    fn reach_room_tile(&mut self) -> &mut Self {
        for _ in 0..10 {
            if matches!(self.front(), Front::Tiles(Tile::Online(_))) {
                break;
            }
            self.tap(KeyCode::ArrowRight);
        }
        self
    }

    fn leave_room(&mut self) -> &mut Self {
        self.reach_room_tile().tap(KeyCode::Enter)
    }

    fn front(&self) -> &Front {
        self.0.world().resource()
    }

    fn write(&mut self, key: Key) -> &mut Self {
        self.tell(KeyCode::F24, key.clone(), ButtonState::Pressed);
        self.tell(KeyCode::F24, key, ButtonState::Released);
        self.0.update();
        self
    }

    fn write_code(&mut self, code: &str) -> &mut Self {
        self.tap(KeyCode::F4);
        for letter in code.chars() {
            self.write(Key::Character(letter.to_string().into()));
        }
        self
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

fn printed(key: KeyCode) -> Key {
    match key {
        KeyCode::Escape => Key::Escape,
        KeyCode::Enter => Key::Enter,
        KeyCode::Space => Key::Space,
        _ => Key::Unidentified(NativeKey::Unidentified),
    }
}

const LEFT: Device = Device::Keyboard(Half::Left);
const RIGHT: Device = Device::Keyboard(Half::Right);

#[test]
fn the_drift_button_joins_tells_who_is_ready_and_leaves_when_held() {
    let mut station = Station::new();
    station
        .press(KeyCode::Space)
        .wait(1.5)
        .release(KeyCode::Space);
    station.tap(KeyCode::ShiftRight);
    assert_eq!(station.devices(), [LEFT, RIGHT], "holding it joins too");
    let ready = |station: &Station| {
        let players = station.0.world().resource::<LocalPlayers>().players();
        let ready = players
            .iter()
            .map(|p| p.stance.readiness() == Readiness::Ready);
        ready.collect::<Vec<_>>()
    };
    station.tap(KeyCode::Space);
    assert_eq!(ready(&station), [true, false]);
    assert!(station.shows("Prêt"));
    station.tap(KeyCode::Space);
    assert_eq!(ready(&station), [false, false]);
    assert!(!station.shows("Prêt"));
    station.press(KeyCode::Space).wait(0.8);
    assert_eq!(station.devices(), [LEFT, RIGHT]);
    station.wait(0.3).release(KeyCode::Space);
    assert_eq!(station.devices(), [RIGHT]);

    let pad = station.gamepad();
    station.hold(pad, GamepadButton::RightTrigger);
    assert_eq!(station.devices(), [RIGHT, Device::Gamepad(pad)]);
}

#[test]
fn a_race_starts_by_itself_once_everyone_is_ready() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    station.tap(KeyCode::Space).wait(4.0);
    assert_eq!(station.screen(), Screen::Lobby);
    station
        .tap(KeyCode::Space)
        .tap(KeyCode::ShiftRight)
        .wait(4.0);
    assert_eq!(station.screen(), Screen::Lobby, "one took it back");
    station.tap(KeyCode::Space).wait(1.5);
    assert!(station.shows("Départ dans 2"));
    station.tap(KeyCode::Space).wait(2.0);
    assert_eq!(station.screen(), Screen::Race);
    assert_eq!(station.devices(), [LEFT, RIGHT]);

    station.tap(KeyCode::Escape).wait(4.0);
    assert_eq!(station.screen(), Screen::Lobby, "they say it again");
}

#[test]
fn nothing_said_after_the_draw_counts() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    station.wait(0.5);
    let said = |station: &Station| {
        let players = station.0.world().resource::<LocalPlayers>().players();
        let stances = players.into_iter().map(|player| player.stance);
        (stances.collect::<Vec<_>>(), karts(station))
    };
    let before = said(&station);
    assert_eq!(before.0, [Stance::Ready, Stance::Ready]);
    station
        .tap(KeyCode::Space)
        .tap(KeyCode::Enter)
        .karts("-")
        .wait(0.5);
    assert_eq!(said(&station), before);
    station.wait(2.5);
    assert_eq!(station.screen(), Screen::Race);
}

#[test]
fn the_host_may_decide_for_everyone() {
    let mut station = Station::new();
    let host_decides = |station: &mut Station| {
        let world = station.0.world_mut();
        world.resource_mut::<Settings>().governance = Governance::Host;
        station.0.update();
        station.table().view().unwrap().governance
    };
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    assert_eq!(host_decides(&mut station), Governance::Host);
    station.tap(KeyCode::Enter);
    assert_eq!(station.screen(), Screen::Race, "without a vote");

    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::Space);
    station.wait(0.5);
    assert_eq!(host_decides(&mut station), Governance::Together, "drawn");
    station.wait(3.0);
    assert_eq!(station.screen(), Screen::Race);
    assert_eq!(host_decides(&mut station), Governance::Host, "afterwards");
}

#[test]
fn a_vote_is_shown_beside_who_votes() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    let before = station.count("La maison");
    station.tap(KeyCode::Enter);
    assert!(station.count("La maison") > before);
    assert!(!station.shows("Prêt"));
}

#[test]
fn one_press_starts_a_race_for_who_presses() {
    let mut station = Station::new();
    station.tap(KeyCode::Enter);
    assert_eq!(station.screen(), Screen::Race);
    assert_eq!(station.devices(), [LEFT]);

    for (key, half) in [
        (KeyCode::ArrowUp, RIGHT),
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
        players.join(Device::Gamepad(pad), Wish::default());
    }
    assert_eq!(players.iter().count(), 10);
}

#[test]
fn a_card_shows_the_key_that_changes_the_driving() {
    let mut station = Station::new();
    station.tap(KeyCode::Space);
    assert!(station.shows("E") && station.shows("conduite auto"));
    station.tap(KeyCode::KeyE);
    assert!(station.shows("conduite manuelle") && !station.shows("conduite auto"));
    station.tap(KeyCode::ShiftRight);
    assert!(station.shows("Ctrl droite") && station.shows("conduite auto"));
}

#[test]
fn only_the_first_player_of_a_computer_finds_their_kart_again() {
    let mut station = Station::new();
    let kart = |vehicle| Wish {
        vehicle: Some(vehicle),
        ..Wish::default()
    };
    let wishes = |station: &Station| {
        let players = station.0.world().resource::<LocalPlayers>().players();
        players.iter().map(|player| player.wish).collect::<Vec<_>>()
    };
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    assert_eq!(wishes(&station), [Wish::default(); 2]);
    station.reach_room_tile().tap(KeyCode::ArrowDown);
    station.tap(KeyCode::Enter);
    assert!(matches!(station.front(), Front::Garage(_)));
    station.tap(KeyCode::KeyD).tap(KeyCode::ArrowDown);
    let chosen = wishes(&station);
    assert_eq!(chosen[0], kart(Vehicle::Soapbox));
    assert_ne!(chosen[1], chosen[0]);

    station.tap(KeyCode::Escape);
    station.press(KeyCode::Space).press(KeyCode::ShiftRight);
    station.wait(1.1);
    station.release(KeyCode::Space).release(KeyCode::ShiftRight);
    station.wait(0.1);
    assert_eq!(wishes(&station), []);
    station.tap(KeyCode::ShiftRight).tap(KeyCode::Space);
    assert_eq!(wishes(&station), [chosen[0], Wish::default()]);
}

#[test]
fn two_halves_of_a_keyboard_drive_two_karts() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    station.tap(KeyCode::ControlRight).tap(KeyCode::Enter);
    assert_eq!(station.screen(), Screen::Lobby, "it is a vote");
    station.tap(KeyCode::Space).wait(3.5);
    assert_eq!(station.screen(), Screen::Race);
    let modes: Vec<_> = station
        .0
        .world()
        .resource::<LocalPlayers>()
        .iter()
        .filter_map(|p| match p.control {
            Control::Holding { driving, .. } => Some(driving),
            Control::Phone(_) => None,
        })
        .collect();
    assert_eq!(modes, [DrivingMode::Automatic, DrivingMode::Manual]);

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
        bodies.first().map_or(f32::NAN, |(.., body)| body.heading())
    };
    let (from, to) = (heading(0.0), heading(1.0));
    assert!(to - from > 0.005 && to - from < 0.02, "{from} {to}");
    let mut karts = station.driving().race().karts();
    let first = karts.next().unwrap().1;
    assert!((first.body().heading() - to).abs() < 1e-5);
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
    assert_eq!(station.looking(), [Up; 4]);
    station.release(KeyCode::KeyE).press(KeyCode::Tab);
    assert_eq!(station.looking(), [Down, Up, Up, Up]);
    station.release(KeyCode::Tab).press(KeyCode::ControlRight);
    assert_eq!(station.looking(), [Up, Down, Up, Up]);
    station.release(KeyCode::ControlRight);
    station.click(pad, GamepadButton::North);
    assert_eq!(station.looking(), [Up, Up, Down, Up]);
    assert_eq!(station.inputs(), before, "nothing is asked of the karts");
    station.0.world_mut().despawn(pad);
    assert_eq!(station.looking(), [Up; 4]);
}

#[test]
fn whoever_has_the_keyboard_alone_sees_the_standings_with_either_key() {
    for join in [KeyCode::Space, KeyCode::ShiftRight] {
        let mut station = Station::new();
        station.tap(join).tap(KeyCode::Enter).wait(0.1);
        for key in [KeyCode::Tab, KeyCode::ControlRight] {
            station.press(key);
            assert_eq!(station.looking(), [Button::Down], "{join:?} and {key:?}");
            station.release(key).wait(0.1);
            assert_eq!(station.looking(), [Button::Up]);
        }
    }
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
fn a_race_that_is_over_goes_back_to_the_menu_with_its_results() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::Enter).wait(4.0);
    station.tap(KeyCode::Enter);
    assert!(station.driving().race().clock() > 0.9, "not over");

    let time = loop {
        station.steer_along();
        if let Some(time) = station.finish_time() {
            break time;
        }
        assert!(station.driving().race().clock() < 200.0);
    };
    station.tap(KeyCode::Enter).wait(2.5);
    assert_eq!(station.screen(), Screen::Race, "the result is read first");
    station.wait(1.0);
    assert_eq!(station.screen(), Screen::Lobby);
    let hundredths = (time * 100.0) as u32;
    let time = format!(
        "{}:{:02}.{:02}",
        hundredths / 6000,
        hundredths / 100 % 60,
        hundredths % 100
    );
    assert!(station.shows(&time), "{time}");
    station.tap(KeyCode::Escape);
    assert!(!station.shows(&time), "they are put away");
    assert_eq!(*station.front(), Front::Tiles(Tile::Play));

    station.tap(KeyCode::Enter);
    assert_eq!(station.screen(), Screen::Race);
    assert!(station.driving().race().clock() < -2.8);
}

const ANNE: PhoneKey = PhoneKey::new([1; 16]);
const BRUNO: PhoneKey = PhoneKey::new([2; 16]);

#[test]
fn phones_play_while_connected_and_at_most_ten() {
    let mut players = LocalPlayers::default();
    players.join(LEFT, Wish::default());
    players.follow_phones(&[ANNE, BRUNO]);
    players.follow_phones(&[BRUNO]);
    let holding = Control::Holding {
        device: LEFT,
        driving: DrivingMode::Automatic,
    };
    let now: Vec<_> = players.iter().map(|player| player.control).collect();
    assert_eq!(now, [holding, Control::Phone(BRUNO)]);
    assert_eq!(players.seat(ANNE, 0..10, |_| true), Seat::Waiting);
    assert!(matches!(
        players.seat(BRUNO, 0..10, |_| true),
        Seat::Playing { number: 2, .. }
    ));

    let crowd: Vec<_> = (1..=12).map(|i| PhoneKey::new([i; 16])).collect();
    players.follow_phones(&crowd);
    assert_eq!(players.iter().count(), 10);
    assert_eq!(players.seat(crowd[11], 0..10, |_| true), Seat::Waiting);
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
    assert!(station.shows("Téléphone, serveur"));
}

#[tokio::test]
async fn a_phone_drives_its_kart() {
    let (mut station, server, token) = with_phones().await;
    let mut phone = FakePhone::join(&server, token, ANNE).await;
    phone.open().await;
    phone.run(MOMENT).await;
    station.wait(0.1);
    let readiness = |phone: &FakePhone| match phone.seats.last() {
        Some(Seat::Playing { readiness, .. }) => *readiness,
        _ => None,
    };
    phone.run(MOMENT).await;
    assert_eq!(readiness(&phone), Some(Readiness::Preparing));
    phone.ask(Ask::Ready);
    phone.run(MOMENT).await;
    station.wait(0.1);
    phone.run(MOMENT).await;
    assert_eq!(readiness(&phone), Some(Readiness::Ready));
    station.tap(KeyCode::Space).tap(KeyCode::Enter).wait(3.5);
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
    assert_eq!(readiness(&phone), None, "in a race");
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
    let first = race.lines.iter().find(|line| line.number == 1).unwrap();
    assert_eq!(first.color, [253, 221, 4], "the yellow of the first kart");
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
    station.tap(KeyCode::Enter).tap(KeyCode::Space).wait(3.5);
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
            let body = kart.body();
            assert_eq!(shown.position, body.position);
            assert!(shown.orientation.abs_diff_eq(body.orientation, 1e-6));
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
    let open = |s: &[&mut Station]| {
        let table = s[0].table();
        matches!(table.standing(), Standing::In(_)) && table.view().is_some()
    };
    Station::play_until(&mut [station], "the room", open).await;
    let view = station.table().standing();
    let code = if let Standing::In(code) = view {
        Some(code)
    } else {
        None
    };
    code.unwrap()
}

fn stations(station: &Station) -> Vec<usize> {
    let view = station.table().view();
    view.map_or(vec![], |view| view.crews().collect())
}

#[tokio::test]
async fn whoever_plays_alone_in_a_room_starts_at_once() {
    let [mut tv, mut computer] = online().await;
    let code = open_room(&mut tv).await;
    computer.write_code(&code.to_string());
    let mut both = [&mut tv, &mut computer];
    let together = |s: &[&mut Station]| s.iter().all(|s| stations(s).len() == 2);
    Station::play_until(&mut both, "both in the room", together).await;
    both[1].tap(KeyCode::Enter);
    let racing = |s: &[&mut Station]| {
        // The television starts a race instead of voting until it hears of the other player.
        s[1].screen() == Screen::Race && stations(s[0]) == [0, 1]
    };
    Station::play_until(&mut both, "the race", racing).await;
    assert_eq!(both[1].devices(), [LEFT]);
    assert_eq!(both[0].screen(), Screen::Lobby);

    both[0].tap(KeyCode::Enter);
    assert_eq!(both[0].devices(), [LEFT]);
    let voted = |s: &[&mut Station]| {
        let view = s[1].table().view().unwrap();
        let vote = Stance::Voted(view.cup.clone());
        view.stations[0]
            .players
            .iter()
            .any(|player| player.stance == vote)
    };
    Station::play_until(&mut both, "a vote for the next race", voted).await;
    assert_eq!(both[0].screen(), Screen::Lobby);
}

#[tokio::test]
async fn a_friend_is_listed_as_soon_as_they_join_the_room() {
    let [mut tv, mut computer] = online().await;
    tv.tap(KeyCode::Space);
    let code = open_room(&mut tv).await;
    computer.tap(KeyCode::Space);
    computer.write_code(&code.to_string().to_lowercase());
    let listed = |s: &[&mut Station]| stations(s[0]) == [1, 1];
    Station::play_until(&mut [&mut tv], "the friend before any press", listed).await;
}

#[tokio::test]
async fn a_split_screen_and_another_computer_race_together() {
    let [mut tv, mut computer] = online().await;
    tv.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    let code = open_room(&mut tv).await;
    computer.tap(KeyCode::Space);
    let typed = code.to_string().to_lowercase();
    computer.write_code(&typed);
    assert_eq!(*computer.front(), Front::Tiles(Tile::Play));
    let mut both = [&mut tv, &mut computer];
    let together = |s: &[&mut Station]| s.iter().all(|s| stations(s) == [2, 1]);
    Station::play_until(&mut both, "both in the room", together).await;
    assert!(both[0].table().is_host() && !both[1].table().is_host());
    assert_eq!(both[1].table().places(), 2..10);
    let rule = "La course part quand tout le monde est prêt";
    assert!(both[0].shows(rule) && both[0].shows("2 écrans"));
    assert!(both[1].shows(rule) && both[1].shows("Voter"));
    assert_eq!(both[0].count("Autre écran"), 1);
    assert_eq!(both[1].count("Autre écran"), 2);
    assert_eq!(both[1].count("Clavier gauche"), 1);

    both[1].tap(KeyCode::Enter);
    assert_eq!(both[1].screen(), Screen::Lobby, "it is a vote");
    both[1].0.init_resource::<Entered>();
    both[1]
        .0
        .add_systems(OnEnter(Screen::Race), |mut entered: ResMut<Entered>| {
            entered.0 += 1
        });
    both[0].tap(KeyCode::Enter).tap(KeyCode::Space);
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
        // Karts that bump into each other at the start take longer.
        let fast = |(_, kart): (_, &Kart)| kart.body().speed() > 5.0;
        let moving = |s: &Station| s.driving().race().karts().all(fast);
        s.iter().all(|s| moving(s))
    };
    Station::play_until(&mut both, "the start", gone).await;
    for station in &both {
        assert!(!station.driving().is_waiting());
    }

    both[0].tap(KeyCode::Escape);
    assert_eq!(both[1].screen(), Screen::Race, "it goes on");
    both[1].tap(KeyCode::Escape);
    let lobby = |s: &[&mut Station]| s.iter().all(|s| s.screen() == Screen::Lobby);
    Station::play_until(&mut both, "the lobby", lobby).await;
    assert_eq!(both[1].0.world().resource::<Entered>().0, 1);
    assert_eq!(both[1].tick_length(), TICK);
    both[1].leave_room();
    assert_eq!(both[1].table().standing(), Standing::Home);
    let alone = |s: &[&mut Station]| stations(s[0]) == [2];
    Station::play_until(&mut both, "the computer to leave", alone).await;
    assert_eq!(both[0].screen(), Screen::Lobby, "it does not go back");

    both[1].tap(KeyCode::ArrowLeft).tap(KeyCode::Enter);
    assert_eq!(both[1].driving().views(), 0..1, "home again");
}

#[tokio::test]
async fn leaving_a_race_keeps_the_station_in_the_room() {
    let [mut host, mut guest] = online().await;
    host.tap(KeyCode::Space);
    let code = open_room(&mut host).await;
    guest.tap(KeyCode::Space).write_code(&code.to_string());
    let mut both = [&mut host, &mut guest];
    let together = |s: &[&mut Station]| s.iter().all(|s| stations(s) == [1, 1]);
    Station::play_until(&mut both, "both in the room", together).await;
    both[1].karts("-");
    let smaller = |s: &[&mut Station]| s.iter().all(|s| karts(s) == Some(9));
    Station::play_until(&mut both, "one kart less", smaller).await;
    assert!(both[0].shows("9 karts, dont 7 bots"));
    assert!(both[1].shows("9 karts, dont 7 bots"));
    both[0].tap(KeyCode::Enter);
    both[1].tap(KeyCode::Enter);
    let racing = |s: &[&mut Station]| s.iter().all(|s| s.screen() == Screen::Race);
    Station::play_until(&mut both, "the race", racing).await;
    both[1].tap(KeyCode::Escape).wait(0.1);
    assert_eq!(both[1].screen(), Screen::Lobby);
    let left = |s: &[&mut Station]| {
        matches!(s[1].table().standing(), Standing::In(_)) && stations(s[0]) == [1, 1]
    };
    Station::play_until(&mut both, "the room", left).await;
    both[1].wait(0.5);
    assert_eq!(both[1].screen(), Screen::Lobby);
    assert_eq!(both[0].screen(), Screen::Race);
}

#[tokio::test]
async fn a_code_is_typed_corrected_and_refused() {
    let [mut station, _] = online().await;
    station
        .tap(KeyCode::F4)
        .tap(KeyCode::Space)
        .tap(KeyCode::Enter);
    assert!(
        station.devices().is_empty(),
        "the keys write, and do not play"
    );
    for _ in 0..7 {
        station.write(Key::Character("7".into()));
    }
    assert_eq!(station.count("7"), 15, "for a keyboard and for a gamepad");
    station.write(Key::Backspace);
    assert_eq!(station.count("7"), 13);
    assert!(matches!(station.front(), Front::Code(_)));
    station.write(Key::Escape);
    let join = Front::Tiles(Tile::Online(Entrance::Join));
    assert_eq!(*station.front(), join);

    station.write_code("0000-0000");
    let refused = |s: &[&mut Station]| {
        s[0].table().standing() == Standing::Refused(EntryRefusal::UnknownRoom)
    };
    Station::play_until(&mut [&mut station], "the refusal", refused).await;
    assert!(station.shows("Aucun salon n'a ce code"));
    assert_eq!(*station.front(), join, "the tile that tells why");
    station.tap(KeyCode::Enter);
    assert_eq!(station.table().standing(), Standing::Home);

    station.write_code("0000-0000");
    Station::play_until(&mut [&mut station], "the refusal", refused).await;
    assert!(station.shows("Aucun salon n'a ce code"));
    station.tap(KeyCode::ArrowLeft).tap(KeyCode::Enter);
    assert_eq!(station.screen(), Screen::Race, "at home, all the same");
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
    assert!(both[1].shows("Une course est en cours. Vous jouerez la prochaine"));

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
    both[1].tap(KeyCode::Space);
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
    station.tap(KeyCode::Escape).leave_room();
    assert_eq!(station.table().standing(), Standing::Home);
}

#[test]
fn rooms_need_a_server() {
    let mut station = Station::new();
    station.tap(KeyCode::F2).tap(KeyCode::F4);
    assert_eq!(station.table().standing(), Standing::Home);
    assert_eq!(*station.front(), Front::Tiles(Tile::Play));
}

#[test]
fn the_lobby_is_written_again_in_another_language() {
    let mut station = Station::new();
    station.tap(KeyCode::Space);
    let [french, english] = [
        ["Jouer ici", "Clavier gauche"],
        ["Play here", "Left keyboard"],
    ];
    let mut told = |lines: [&str; 2]| lines.map(|line| station.shows(line));
    assert_eq!((told(french), told(english)), ([true; 2], [false; 2]));
    station.tap(KeyCode::F9);
    let mut told = |lines: [&str; 2]| lines.map(|line| station.shows(line));
    assert_eq!((told(french), told(english)), ([false; 2], [true; 2]));
}

fn karts(station: &Station) -> Option<usize> {
    station.table().view().map(|view| view.grid.get())
}

#[test]
fn the_size_of_the_grid_is_chosen_in_the_lobby() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    assert!(station.shows("10 karts, dont 8 bots"));
    station.karts("+");
    assert_eq!(karts(&station), Some(10), "a grid holds no more");
    (0..7).for_each(|_| _ = station.karts("-"));
    assert!(station.shows("3 karts, dont 1 bot"));
    station.karts("-").karts("-");
    assert!(station.shows("2 karts"));
    let pad = station.gamepad();
    station.click(pad, GamepadButton::RightTrigger2);
    assert_eq!(
        karts(&station),
        Some(3),
        "nothing was kept below the players"
    );
    station.click(pad, GamepadButton::LeftTrigger2);
    assert_eq!(karts(&station), Some(2));
    station.tap(KeyCode::Enter).tap(KeyCode::Space).wait(3.5);
    assert_eq!(station.driving().race().karts().count(), 2);
}

#[test]
fn a_key_that_stays_down_goes_on() {
    let mut station = Station::new();
    let minus = Key::Character("-".into());
    station.tell(KeyCode::Minus, minus.clone(), ButtonState::Pressed);
    station.wait(0.3);
    assert_eq!(karts(&station), Some(9));
    station.wait(0.5);
    let before = karts(&station).unwrap();
    assert!((3..8).contains(&before), "{before}");
    station.tell(KeyCode::Minus, minus, ButtonState::Released);
    station.wait(0.5);
    assert_eq!(karts(&station), Some(before));
}

fn closes(station: &Station) -> bool {
    let closing = station
        .0
        .world()
        .resource::<Messages<WindowCloseRequested>>();
    !closing.is_empty()
}

#[test]
fn the_game_closes_only_after_an_answer() {
    let mut station = Station::new();
    station
        .0
        .world_mut()
        .spawn((Window::default(), PrimaryWindow));
    let stay = Front::Leaving {
        from: Tile::Play,
        answer: Answer::Stay,
    };
    station.press(KeyCode::Escape).wait(2.0);
    assert_eq!(*station.front(), stay, "the first press only asks");
    station.release(KeyCode::Escape).tap(KeyCode::Enter);
    assert_eq!(*station.front(), Front::Tiles(Tile::Play));

    station.tap(KeyCode::Escape).tap(KeyCode::Escape).wait(1.5);
    assert_eq!(
        *station.front(),
        Front::Tiles(Tile::Play),
        "let go too soon"
    );
    station.tap(KeyCode::Escape).press(KeyCode::Escape);
    station.wait(0.8);
    assert!(!closes(&station));
    station.wait(0.2);
    assert!(closes(&station));

    let mut station = Station::new();
    station
        .0
        .world_mut()
        .spawn((Window::default(), PrimaryWindow));
    let pad = station.gamepad();
    station.click(pad, GamepadButton::East);
    station.click(pad, GamepadButton::DPadRight);
    assert!(!closes(&station));
    station.push(pad, GamepadButton::South, 1.0);
    station.0.update();
    assert!(closes(&station));
}

#[test]
fn the_keys_of_a_race_mean_nothing_to_the_menu_after_it() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::Enter);
    station.press(KeyCode::ArrowRight).tap(KeyCode::Escape);
    station.wait(1.0);
    assert_eq!(station.screen(), Screen::Lobby);
    assert_eq!(*station.front(), Front::Tiles(Tile::Play));
}
