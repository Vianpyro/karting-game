//! Plays without a window, through the same keys and buttons as a player.

use std::time::Duration;

use bevy::input::InputPlugin;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use game::devices::{Acceleration, Device, Half};
use game::players::LocalPlayers;
use game::race::{Driving, Inputs};
use game::views::{cell, cells};
use game::{Screen, lobby, race};
use input::{Button, Pedal};

struct Station(App);

impl Station {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, InputPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                25,
            )))
            .init_state::<Screen>()
            .add_plugins(race::plugin)
            .add_systems(
                Update,
                lobby::join_and_start.run_if(in_state(Screen::Lobby)),
            );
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
        players.iter().map(|p| p.device).collect()
    }

    fn screen(&self) -> Screen {
        *self.0.world().resource::<State<Screen>>().get()
    }

    fn inputs(&self) -> &[input::DriveInput] {
        &self.0.world().resource::<Inputs>().0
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

    fn driving(&self) -> &Driving {
        self.0.world().resource::<Driving>()
    }
}

const LEFT: Device = Device::Keyboard(Half::Left);
const RIGHT: Device = Device::Keyboard(Half::Right);

#[test]
fn the_drift_button_joins_then_leaves() {
    let mut station = Station::new();
    station.tap(KeyCode::Enter);
    assert_eq!(station.screen(), Screen::Lobby, "nobody has joined");

    station.tap(KeyCode::Space).tap(KeyCode::ShiftRight);
    assert_eq!(station.devices(), [LEFT, RIGHT]);
    station.tap(KeyCode::Space);
    assert_eq!(station.devices(), [RIGHT]);

    let pad = station.gamepad();
    station.hold(pad, GamepadButton::RightTrigger);
    assert_eq!(station.devices(), [RIGHT, Device::Gamepad(pad)]);
}

#[test]
fn a_station_holds_at_most_ten_players() {
    let mut players = LocalPlayers::default();
    assert!(players.grid().is_none());
    for index in 0..12 {
        let pad = Entity::from_raw_u32(index).unwrap_or(Entity::PLACEHOLDER);
        players.toggle(Device::Gamepad(pad));
    }
    assert_eq!(players.iter().count(), 10);
    assert!(players.grid().is_some());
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
        .map(|p| p.acceleration)
        .collect();
    assert_eq!(modes, [Acceleration::Automatic, Acceleration::Manual]);

    station.press(KeyCode::KeyA).press(KeyCode::ShiftRight);
    let [left, right] = station.inputs() else {
        panic!("one input per kart");
    };
    assert_eq!((left.steer.get(), left.pedal), (-1.0, Pedal::Accelerate));
    assert_eq!((right.steer.get(), right.pedal), (0.0, Pedal::Coast));
    assert_eq!((left.drift, right.drift), (Button::Up, Button::Down));

    station.press(KeyCode::KeyS).press(KeyCode::ArrowUp);
    station.press(KeyCode::ArrowRight).press(KeyCode::KeyD);
    let [left, right] = station.inputs() else {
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
    assert_eq!(station.inputs()[0], input::DriveInput::default());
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
        let from = driving.between(0.0).next().map(|(.., body)| body.position);
        let at = driving.between(t).next().map(|(.., body)| body.position);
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
        let mut bodies = station.driving().between(t);
        bodies.next().map_or(f32::NAN, |(.., body)| body.heading)
    };
    let (from, to) = (heading(0.0), heading(1.0));
    assert!(to - from > 0.005 && to - from < 0.02, "{from} {to}");
    let mut karts = station.driving().race().karts();
    assert!(karts.all(|(_, kart)| (kart.body().heading - to).abs() < 1e-5));
    assert!((heading(0.25) - from - (to - from) / 4.0).abs() < 1e-5);
}

#[test]
fn views_cover_the_screen_without_overlapping() {
    for screen in [UVec2::new(3840, 2160), UVec2::new(1366, 769)] {
        for players in 1..=10 {
            let grid = cells(players);
            assert!((grid.x * grid.y) as usize >= players);
            let area = |index| {
                let size = cell(index, players, screen).size();
                size.x * size.y
            };
            let whole: u32 = (0..(grid.x * grid.y) as usize).map(area).sum();
            assert_eq!(whole, screen.x * screen.y, "{players} on {screen}");
        }
    }
    assert_eq!(
        cell(1, 2, UVec2::new(2560, 1440)),
        URect::new(1280, 0, 2560, 1440)
    );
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
fn a_long_frame_slows_the_race_instead_of_skipping_it() {
    let mut station = Station::new();
    station.tap(KeyCode::Space).tap(KeyCode::Enter).wait(0.5);
    let before = station.driving().race().clock();
    station
        .0
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(2)));
    station.0.update();
    let ticks = (station.driving().race().clock() - before) * 120.0;
    assert!((7.0..=9.0).contains(&ticks.round()), "{ticks}");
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
