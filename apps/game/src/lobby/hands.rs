//! Turns keys, buttons, sticks and the mouse into what is asked of the menu, in their order.

use std::time::Duration;

use bevy::ecs::system::SystemParam;
use bevy::input::ButtonState;
use bevy::input::gamepad::GamepadButtonStateChangedEvent;
use bevy::input::keyboard::{Key, KeyboardFocusLost, KeyboardInput};
use bevy::input::mouse::MouseButtonInput;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::ui::{ComputedStackIndex, UiGlobalTransform};
use bevy::window::{CursorMoved, PrimaryWindow};
use protocol::pairing::{Ask, PhoneKey};

use super::front::{Act, Front, Goal, Way};
use crate::devices::{Device, Devices, Half, Letters};
use crate::players::Controller;
use crate::texts::Language;

/// Before a key that stays down moves again, then between two moves.
const FIRST: Duration = Duration::from_millis(350);
const NEXT: Duration = Duration::from_millis(80);
/// How far a stick is pushed to move, and how far it comes back before it can move again.
const PUSHED: f32 = 0.6;
const RELEASED: f32 = 0.4;

/// What a player can press on the screen.
#[derive(Component)]
pub(crate) struct Target(pub(crate) Goal);

/// The last thing that was used, which the help talks about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Hand {
    #[default]
    Keyboard,
    Gamepad(Entity),
    Mouse,
    Phone(PhoneKey),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Key(KeyCode),
    Pad(Entity, GamepadButton),
    Stick(Entity),
}

#[derive(Default, Resource)]
pub(crate) struct Hands {
    pub(crate) hand: Hand,
    /// The last half of the keyboard that was used.
    pub(crate) half: Half,
    /// As the keyboard showed, once one of its keys told.
    letters: Option<Letters>,
    held: Option<(Button, Act, Duration)>,
    /// What asked to go back, until it is let go.
    back: Option<Button>,
    sticks: HashMap<Entity, Way>,
    /// Where the button of the mouse went down.
    mouse: Option<Goal>,
}

impl Hands {
    /// Who plays when a race is started with this hand.
    pub(crate) fn controller(&self) -> Controller {
        match self.hand {
            Hand::Gamepad(pad) => Controller::Device(Device::Gamepad(pad)),
            Hand::Keyboard | Hand::Mouse => Controller::Device(Device::Keyboard(self.half)),
            Hand::Phone(key) => Controller::Phone(key),
        }
    }

    pub(super) fn ask(&mut self, phone: PhoneKey, ask: Ask, front: &Front) -> Act {
        self.hand = Hand::Phone(phone);
        match ask {
            Ask::Start => Act::Start,
            Ask::Left => Act::Move(Way::Left),
            Ask::Right => Act::Move(Way::Right),
            Ask::Up => Act::Move(Way::Up),
            Ask::Down => Act::Move(Way::Down),
            Ask::Press => Act::Press,
            Ask::Ready => Act::Ready,
            // A phone does not tell when it lets go, so it cannot hold the way out.
            Ask::Back => Act::Click(Goal::Back),
            Ask::Page if matches!(front, Front::Code(_)) => Act::Erase,
            Ask::Page => Act::Page,
        }
    }

    /// What is printed on the keyboard. Its language is only a guess.
    pub(crate) fn letters(&self, language: Language) -> Letters {
        self.letters.unwrap_or(match language {
            Language::English => Letters::Wasd,
            Language::French => Letters::Zqsd,
        })
    }

    fn press(&mut self, button: Button, act: Act, now: Duration) -> Act {
        self.hand = match button {
            Button::Key(_) => Hand::Keyboard,
            Button::Pad(pad, _) | Button::Stick(pad) => Hand::Gamepad(pad),
        };
        if act == Act::Back {
            self.back = Some(button);
        }
        self.held = Some((button, act, now + FIRST));
        act
    }

    fn release(&mut self, button: Button) -> Option<Act> {
        self.held.take_if(|(held, ..)| *held == button);
        self.back
            .take_if(|back| *back == button)
            .map(|_| Act::LetGo)
    }

    /// Presses again what stays down.
    pub(crate) fn again(&mut self, front: &Front, now: Duration) -> Option<Act> {
        let (_, act, due) = self.held.as_mut()?;
        if now < *due || !repeats(*act, front) {
            return None;
        }
        // A long frame does not catch up.
        *due = now + NEXT;
        Some(*act)
    }
}

fn repeats(act: Act, front: &Front) -> bool {
    match (act, front) {
        (Act::Move(Way::Left | Way::Right), Front::Settings(row)) => row.has_slider(),
        (Act::Move(_) | Act::Karts(_) | Act::Erase, _) => true,
        _ => false,
    }
}

#[derive(SystemParam)]
pub(super) struct Events<'w, 's> {
    keys: MessageReader<'w, 's, KeyboardInput>,
    buttons: MessageReader<'w, 's, GamepadButtonStateChangedEvent>,
    clicks: MessageReader<'w, 's, MouseButtonInput>,
    moves: MessageReader<'w, 's, CursorMoved>,
    lost: MessageReader<'w, 's, KeyboardFocusLost>,
    pads: Query<'w, 's, (Entity, &'static Gamepad)>,
    devices: Devices<'w, 's>,
    pointer: Pointer<'w, 's>,
}

/// What happened since the last frame. What it means depends on what the menu shows by then.
pub(super) enum Event {
    Key(KeyboardInput),
    Paste,
    Pad(GamepadButtonStateChangedEvent),
    Push(Entity, Option<Way>),
    Point(Option<Goal>),
    Down(Option<Goal>),
    Up(Option<Goal>),
    Lost,
}

/// What the mouse is on.
#[derive(SystemParam)]
pub(crate) struct Pointer<'w, 's> {
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    targets: Query<
        'w,
        's,
        (
            &'static Target,
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static InheritedVisibility,
            &'static ComputedStackIndex,
        ),
    >,
}

impl Pointer<'_, '_> {
    pub(crate) fn goal(&self) -> Option<Goal> {
        let cursor = self.window.single().ok()?.physical_cursor_position()?;
        let under = self
            .targets
            .iter()
            .filter(|(_, node, at, shown, _)| shown.get() && node.contains_point(**at, cursor));
        let top = under.max_by_key(|(.., order)| order.0)?;
        Some(top.0.0)
    }
}

impl Events<'_, '_> {
    pub(super) fn read(&mut self, hands: &mut Hands) -> Vec<Event> {
        hands.half = self.devices.moving().unwrap_or(hands.half);
        let for_tools = self.devices.letters_are_for_tools();
        let is_for_menu = |key: &&KeyboardInput| {
            let is_letter = matches!(key.logical_key, Key::Character(_));
            !(for_tools && is_letter && key.state == ButtonState::Pressed)
        };
        let keys = self.keys.read().filter(is_for_menu);
        let mut events: Vec<_> = keys
            .map(|key| {
                if self.devices.is_paste(key) {
                    Event::Paste
                } else {
                    Event::Key(key.clone())
                }
            })
            .collect();
        events.extend(self.buttons.read().copied().map(Event::Pad));
        for (pad, gamepad) in &self.pads {
            let before = hands.sticks.get(&pad).copied();
            let way = way(gamepad.left_stick(), before);
            if way != before {
                events.push(Event::Push(pad, way));
            }
        }
        let is_moved = self.moves.read().count() > 0;
        if is_moved {
            events.push(Event::Point(self.pointer.goal()));
        }
        let clicks = self.clicks.read();
        for click in clicks.filter(|click| click.button == MouseButton::Left) {
            let goal = self.pointer.goal();
            events.push(match click.state {
                ButtonState::Pressed => Event::Down(goal),
                ButtonState::Released => Event::Up(goal),
            });
        }
        if self.lost.read().count() > 0 {
            events.push(Event::Lost);
        }
        events
    }
}

/// Where a stick is pushed. It keeps its way until it is let go.
fn way(stick: Vec2, before: Option<Way>) -> Option<Way> {
    let far = stick.abs().max_element();
    if far < RELEASED {
        return None;
    }
    if far < PUSHED {
        return before;
    }
    Some(match (stick.x.abs() > stick.y.abs(), stick) {
        (true, Vec2 { x, .. }) if x < 0.0 => Way::Left,
        (true, _) => Way::Right,
        (false, Vec2 { y, .. }) if y < 0.0 => Way::Down,
        (false, _) => Way::Up,
    })
}

impl Event {
    pub(super) fn act(self, hands: &mut Hands, front: &Front, now: Duration) -> Option<Act> {
        match self {
            // Systems press a key again at their own pace.
            Self::Key(key) if key.repeat => None,
            Self::Key(key) => match key.state {
                ButtonState::Pressed => {
                    hands.letters = Letters::told_by(&key).or(hands.letters);
                    let act = key_act(&key, front)?;
                    Some(hands.press(Button::Key(key.key_code), act, now))
                }
                ButtonState::Released => hands.release(Button::Key(key.key_code)),
            },
            Self::Paste => {
                hands.hand = Hand::Keyboard;
                Some(Act::Paste)
            }
            Self::Pad(event) => {
                let button = Button::Pad(event.entity, event.button);
                match event.state {
                    ButtonState::Pressed => {
                        let act = pad_act(event.button, front)?;
                        Some(hands.press(button, act, now))
                    }
                    ButtonState::Released => hands.release(button),
                }
            }
            Self::Push(pad, Some(way)) => {
                hands.sticks.insert(pad, way);
                Some(hands.press(Button::Stick(pad), Act::Move(way), now))
            }
            Self::Push(pad, None) => {
                hands.sticks.remove(&pad);
                hands.release(Button::Stick(pad))
            }
            Self::Point(goal) => {
                hands.hand = Hand::Mouse;
                goal.map(Act::Point)
            }
            Self::Down(goal) => {
                (hands.hand, hands.mouse) = (Hand::Mouse, goal);
                None
            }
            // Leaving the button before letting go takes the press back.
            Self::Up(goal) => {
                let from = hands.mouse.take();
                goal.filter(|goal| from == Some(*goal)).map(Act::Click)
            }
            Self::Lost => {
                hands.held = None;
                hands.back.take().map(|_| Act::LetGo)
            }
        }
    }
}

fn key_act(key: &KeyboardInput, front: &Front) -> Option<Act> {
    if let Front::Mine(mine) = front
        && mine.is_typing()
    {
        return match &key.logical_key {
            Key::Escape => Some(Act::Back),
            Key::Enter => Some(Act::Press),
            Key::Backspace => Some(Act::Erase),
            Key::Space => Some(Act::Write(' ')),
            Key::Character(text) => text.chars().next().map(Act::Write),
            _ => None,
        };
    }
    if let Front::Code(_) = front {
        return match &key.logical_key {
            Key::Escape => Some(Act::Back),
            Key::Backspace => Some(Act::Erase),
            Key::Character(text) => text.chars().next().map(Act::Write),
            _ => None,
        };
    }
    Some(match key.key_code {
        KeyCode::ArrowLeft | KeyCode::KeyA => Act::Move(Way::Left),
        KeyCode::ArrowRight | KeyCode::KeyD => Act::Move(Way::Right),
        KeyCode::ArrowUp | KeyCode::KeyW => Act::Move(Way::Up),
        KeyCode::ArrowDown | KeyCode::KeyS => Act::Move(Way::Down),
        KeyCode::Enter | KeyCode::NumpadEnter => Act::Press,
        KeyCode::Escape => Act::Back,
        KeyCode::Tab => Act::Page,
        KeyCode::F1 => Act::Settings,
        KeyCode::F2 => Act::Create,
        KeyCode::F4 => Act::Join,
        _ => match &key.logical_key {
            Key::Character(text) if text == "-" => Act::Karts(-1),
            // The same key without Shift, on many keyboards.
            Key::Character(text) if text == "+" || text == "=" => Act::Karts(1),
            _ => return None,
        },
    })
}

fn pad_act(button: GamepadButton, front: &Front) -> Option<Act> {
    let has_pages = matches!(
        front,
        Front::Settings(_) | Front::Choosing { .. } | Front::Garage(_)
    );
    Some(match button {
        GamepadButton::DPadLeft => Act::Move(Way::Left),
        GamepadButton::DPadRight => Act::Move(Way::Right),
        GamepadButton::DPadUp => Act::Move(Way::Up),
        GamepadButton::DPadDown => Act::Move(Way::Down),
        GamepadButton::South => Act::Press,
        GamepadButton::East => Act::Back,
        GamepadButton::West => Act::Erase,
        GamepadButton::Start => Act::Start,
        GamepadButton::Select => Act::Garage,
        GamepadButton::LeftTrigger2 | GamepadButton::RightTrigger2 if has_pages => Act::Page,
        GamepadButton::LeftTrigger2 => Act::Karts(-1),
        GamepadButton::RightTrigger2 => Act::Karts(1),
        _ => return None,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::super::front::{Around, Columns, Draft, Offered, Order, Room};
    use super::*;
    use crate::choice::Steps;
    use crate::menu::Page;
    use crate::settings::Row;

    #[test]
    fn a_stick_moves_once_until_it_comes_back() {
        let push = |x, y, before| way(Vec2::new(x, y), before);
        assert_eq!(push(0.5, 0.0, None), None);
        assert_eq!(push(0.9, 0.2, None), Some(Way::Right));
        assert_eq!(push(-0.9, 0.2, None), Some(Way::Left));
        assert_eq!(push(0.1, 0.7, None), Some(Way::Up));
        assert_eq!(push(0.1, -0.7, None), Some(Way::Down));
        assert_eq!(push(0.5, 0.0, Some(Way::Right)), Some(Way::Right));
        assert_eq!(push(0.3, 0.0, Some(Way::Right)), None);
    }

    #[test]
    fn a_phone_stays_when_it_goes_back_from_the_way_out() {
        let phone = PhoneKey::new([7; 16]);
        let mut hands = Hands::default();
        let mut front = Front::default();
        let around = Around {
            room: Room::Stranded,
            offered: Offered {
                steps: Steps::OnlyChoices,
                modes: 1,
                cups: 1,
                cup: 0,
            },
            races: 0,
            mine: super::super::mine::Counts::default(),
            votes: false,
            columns: Columns::Two,
            has_update: false,
            now: Duration::ZERO,
        };
        let mut ask = |ask| {
            let act = hands.ask(phone, ask, &front);
            let order = front.act(act, around).order;
            (front.clone(), order)
        };
        assert!(matches!(ask(Ask::Back).0, Front::Leaving { .. }));
        assert_eq!(ask(Ask::Back), (Front::default(), None));
        ask(Ask::Back);
        ask(Ask::Right);
        assert_eq!(ask(Ask::Press).1, Some(Order::Quit));
        assert_eq!(hands.controller(), Controller::Phone(phone));

        let code = Front::Code(Draft::default());
        assert_eq!(hands.ask(phone, Ask::Page, &code), Act::Erase);
        assert_eq!(hands.ask(phone, Ask::Page, &Front::default()), Act::Page);
    }

    #[test]
    fn a_held_key_moves_again() {
        let ms = Duration::from_millis;
        let mut hands = Hands::default();
        let tiles = Front::default();
        let key = Button::Key(KeyCode::ArrowDown);
        hands.press(key, Act::Move(Way::Down), ms(0));
        let mut moved = |at| hands.again(&tiles, ms(at)).is_some();
        let moves: Vec<_> = (0..60).map(|n| 10 * n).filter(|at| moved(*at)).collect();
        assert_eq!(moves, [350, 430, 510, 590]);
        assert_eq!(hands.release(key), None);
        assert_eq!(hands.again(&tiles, ms(900)), None);
    }

    #[test]
    fn presses_and_choices_are_not_repeated() {
        let later = Duration::from_secs(9);
        let right = Act::Move(Way::Right);
        let choice = Front::Settings(Page::Game.first());
        for (act, front, repeats) in [
            (Act::Press, Front::default(), false),
            (Act::Start, Front::default(), false),
            (Act::Back, Front::default(), false),
            (Act::Karts(1), Front::default(), true),
            (right, choice.clone(), false),
            (Act::Move(Way::Down), choice, true),
            (right, Front::Settings(Row::Volume), true),
        ] {
            let mut hands = Hands::default();
            hands.press(Button::Key(KeyCode::F24), act, Duration::ZERO);
            assert_eq!(hands.again(&front, later).is_some(), repeats, "{act:?}");
        }
    }

    #[test]
    fn only_the_key_that_went_back_is_let_go() {
        let mut hands = Hands::default();
        let [escape, other] = [KeyCode::Escape, KeyCode::KeyE].map(Button::Key);
        hands.press(escape, Act::Back, Duration::ZERO);
        assert_eq!(hands.release(other), None);
        assert_eq!(hands.release(escape), Some(Act::LetGo));
        assert_eq!(hands.release(escape), None);
        hands.press(escape, Act::Back, Duration::ZERO);
        let lost = Event::Lost.act(&mut hands, &Front::default(), Duration::ZERO);
        assert_eq!(lost, Some(Act::LetGo));
    }

    fn key(key_code: KeyCode, logical_key: Key) -> KeyboardInput {
        KeyboardInput {
            key_code,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        }
    }

    #[test]
    fn keys_mean_the_same_wherever_nothing_is_typed() {
        let act = |code, logical| key_act(&key(code, logical), &Front::default());
        for (codes, meant) in [
            ([KeyCode::ArrowLeft, KeyCode::KeyA], Act::Move(Way::Left)),
            ([KeyCode::ArrowRight, KeyCode::KeyD], Act::Move(Way::Right)),
            ([KeyCode::ArrowUp, KeyCode::KeyW], Act::Move(Way::Up)),
            ([KeyCode::ArrowDown, KeyCode::KeyS], Act::Move(Way::Down)),
            ([KeyCode::Enter, KeyCode::NumpadEnter], Act::Press),
            ([KeyCode::Escape; 2], Act::Back),
            ([KeyCode::Tab; 2], Act::Page),
            ([KeyCode::F1; 2], Act::Settings),
            ([KeyCode::F2; 2], Act::Create),
            ([KeyCode::F4; 2], Act::Join),
        ] {
            for code in codes {
                assert_eq!(act(code, Key::Dead(None)), Some(meant), "{code:?}");
            }
        }
        for (text, meant) in [
            ("-", Some(Act::Karts(-1))),
            ("+", Some(Act::Karts(1))),
            ("=", Some(Act::Karts(1))),
            ("x", None),
        ] {
            let logical = Key::Character(text.into());
            assert_eq!(act(KeyCode::F24, logical), meant, "{text}");
        }
    }

    #[test]
    fn buttons_of_a_gamepad_mean_the_same_wherever_nothing_is_set() {
        use GamepadButton::*;
        let settings = Front::Settings(Row::Volume);
        for (button, meant, in_settings) in [
            (DPadLeft, Act::Move(Way::Left), Act::Move(Way::Left)),
            (DPadRight, Act::Move(Way::Right), Act::Move(Way::Right)),
            (DPadUp, Act::Move(Way::Up), Act::Move(Way::Up)),
            (DPadDown, Act::Move(Way::Down), Act::Move(Way::Down)),
            (South, Act::Press, Act::Press),
            (East, Act::Back, Act::Back),
            (West, Act::Erase, Act::Erase),
            (Start, Act::Start, Act::Start),
            (Select, Act::Garage, Act::Garage),
            (LeftTrigger2, Act::Karts(-1), Act::Page),
            (RightTrigger2, Act::Karts(1), Act::Page),
        ] {
            assert_eq!(pad_act(button, &Front::default()), Some(meant));
            assert_eq!(pad_act(button, &settings), Some(in_settings));
        }
        assert_eq!(pad_act(Mode, &settings), None);
    }

    #[test]
    fn a_key_repeated_by_the_system_is_ignored() {
        let mut hands = Hands::default();
        for (repeat, act) in [(false, Some(Act::Press)), (true, None)] {
            let key = KeyboardInput {
                repeat,
                ..key(KeyCode::Enter, Key::Enter)
            };
            let done = Event::Key(key).act(&mut hands, &Front::default(), Duration::ZERO);
            assert_eq!(done, act);
        }
    }

    #[test]
    fn a_click_ends_where_it_began() {
        for (up, act) in [
            (Goal::Stay, Some(Act::Click(Goal::Stay))),
            (Goal::Leave, None),
        ] {
            let mut hands = Hands::default();
            let mut act_on = |event: Event| event.act(&mut hands, &Front::default(), FIRST);
            assert_eq!(act_on(Event::Down(Some(Goal::Stay))), None);
            assert_eq!(act_on(Event::Up(Some(up))), act);
        }
    }

    fn house() -> World {
        let mut world = World::new();
        world.init_resource::<ButtonInput<KeyCode>>();
        world.init_resource::<Messages<KeyboardInput>>();
        world.init_resource::<Messages<GamepadButtonStateChangedEvent>>();
        world.init_resource::<Messages<MouseButtonInput>>();
        world.init_resource::<Messages<CursorMoved>>();
        world.init_resource::<Messages<KeyboardFocusLost>>();
        world.init_resource::<Hands>();
        world
    }

    fn read(world: &mut World) -> Vec<&'static str> {
        let read = |mut events: Events, mut hands: ResMut<Hands>| events.read(&mut hands);
        let events = world.run_system_once(read).unwrap();
        let name = |event: &Event| match event {
            Event::Key(_) => "key",
            Event::Paste => "paste",
            Event::Pad(_) => "pad",
            Event::Push(..) => "push",
            Event::Point(_) => "point",
            Event::Down(_) => "down",
            Event::Up(_) => "up",
            Event::Lost => "lost",
        };
        events.iter().map(name).collect()
    }

    #[test]
    fn only_what_happened_is_read() {
        let mut world = house();
        world.spawn(Gamepad::default());
        assert_eq!(read(&mut world), [""; 0]);

        let window = Entity::PLACEHOLDER;
        world.write_message(CursorMoved {
            window,
            position: Vec2::ZERO,
            delta: None,
        });
        for (button, state) in [
            (MouseButton::Right, ButtonState::Pressed),
            (MouseButton::Left, ButtonState::Pressed),
            (MouseButton::Left, ButtonState::Released),
        ] {
            world.write_message(MouseButtonInput {
                button,
                state,
                window,
            });
        }
        world.write_message(KeyboardFocusLost);
        assert_eq!(read(&mut world), ["point", "down", "up", "lost"]);
    }

    #[test]
    fn a_v_pastes_while_the_command_key_is_held() {
        let command = if cfg!(target_os = "macos") {
            KeyCode::SuperLeft
        } else {
            KeyCode::ControlLeft
        };
        let mut world = house();
        let v = key(KeyCode::KeyV, Key::Character("v".into()));
        world.write_message(v.clone());
        assert_eq!(read(&mut world), ["key"]);

        world.resource_mut::<ButtonInput<KeyCode>>().press(command);
        world.resource_mut::<Messages<KeyboardInput>>().clear();
        world.write_message(v.clone());
        world.write_message(KeyboardInput {
            state: ButtonState::Released,
            ..v
        });
        world.write_message(key(KeyCode::KeyK, Key::Character("k".into())));
        assert_eq!(read(&mut world), ["paste", "key", "key"]);
    }

    #[test]
    fn the_half_of_the_keyboard_used_last_is_kept() {
        let mut world = house();
        for (key, half) in [(KeyCode::ArrowUp, Half::Right), (KeyCode::KeyW, Half::Left)] {
            let mut keys = ButtonInput::default();
            keys.press(key);
            world.insert_resource(keys);
            read(&mut world);
            assert_eq!(world.resource::<Hands>().half, half);
            world.insert_resource(ButtonInput::<KeyCode>::default());
            read(&mut world);
            assert_eq!(world.resource::<Hands>().half, half);
        }
    }

    #[test]
    fn a_stick_is_read_when_it_changes() {
        let mut world = house();
        let pad = world.spawn(Gamepad::default()).id();
        world.resource_mut::<Hands>().sticks.insert(pad, Way::Up);
        assert_eq!(read(&mut world), ["push"], "it came back");
    }
}
