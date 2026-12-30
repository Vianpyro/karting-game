//! Turns keys, buttons and sticks into what a driver asks of a kart.

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
pub use input::DrivingMode;
use input::{Button, DriveInput, Pedal, Steer};

use crate::texts::{Cap, LobbyTexts};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Half {
    #[default]
    Left,
    Right,
}

/// What one local player holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Keyboard(Half),
    /// The entity stays the same when the gamepad is unplugged and plugged back.
    Gamepad(Entity),
}

/// Positions on the keyboard, whatever is printed on the keys.
struct Keys {
    accelerate: KeyCode,
    brake: KeyCode,
    left: KeyCode,
    right: KeyCode,
    drift: KeyCode,
    /// The driving mode, in the lobby.
    option: KeyCode,
    /// In a race, where the driving mode does not change.
    item: KeyCode,
    /// In a race. In the menu, Tab goes to the next page.
    standings: KeyCode,
}

impl Half {
    pub(crate) const fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    const fn keys(self) -> Keys {
        match self {
            Self::Left => Keys {
                accelerate: KeyCode::KeyW,
                brake: KeyCode::KeyS,
                left: KeyCode::KeyA,
                right: KeyCode::KeyD,
                drift: KeyCode::Space,
                option: KeyCode::KeyE,
                item: KeyCode::KeyE,
                standings: KeyCode::Tab,
            },
            Self::Right => Keys {
                accelerate: KeyCode::ArrowUp,
                brake: KeyCode::ArrowDown,
                left: KeyCode::ArrowLeft,
                right: KeyCode::ArrowRight,
                drift: KeyCode::ShiftRight,
                option: KeyCode::ControlRight,
                // Printed the same on every keyboard.
                item: KeyCode::AltRight,
                standings: KeyCode::ControlRight,
            },
        }
    }
}

/// What is printed on the keys of the left half that drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Letters {
    Wasd,
    Zqsd,
}

impl Letters {
    /// The system only tells what a key writes when it is pressed.
    pub(crate) fn told_by(key: &KeyboardInput) -> Option<Self> {
        let Key::Character(letter) = &key.logical_key else {
            return None;
        };
        match (key.key_code, letter.to_lowercase().as_str()) {
            (KeyCode::KeyW, "z") | (KeyCode::KeyA, "q") => Some(Self::Zqsd),
            (KeyCode::KeyW, "w") | (KeyCode::KeyA, "a") => Some(Self::Wasd),
            _ => None,
        }
    }
}

impl Half {
    /// The keys that drive, as a player reads them.
    pub(crate) fn printed(self, letters: Letters, texts: &LobbyTexts) -> &'static str {
        match (self, letters) {
            (Self::Left, Letters::Wasd) => "WASD",
            (Self::Left, Letters::Zqsd) => "ZQSD",
            (Self::Right, _) => (texts.cap)(Cap::Arrows),
        }
    }
}

impl Device {
    /// The key that changes the driving mode in the lobby.
    pub(crate) fn option(self) -> Cap {
        match self {
            Self::Keyboard(Half::Left) => Cap::E,
            Self::Keyboard(Half::Right) => Cap::RightCtrl,
            Self::Gamepad(_) => Cap::Y,
        }
    }

    /// The key that uses an item in a race.
    pub(crate) fn item(self) -> Cap {
        match self {
            Self::Keyboard(Half::Left) => Cap::E,
            Self::Keyboard(Half::Right) => Cap::RightAlt,
            Self::Gamepad(_) => Cap::X,
        }
    }
}

const PAD_ACCELERATE: [GamepadButton; 2] = [GamepadButton::South, GamepadButton::RightTrigger2];
const PAD_BRAKE: [GamepadButton; 2] = [GamepadButton::East, GamepadButton::LeftTrigger2];
const PAD_DRIFT: [GamepadButton; 2] = [GamepadButton::RightTrigger, GamepadButton::LeftTrigger];
/// The driving mode in the lobby, and the standings in a race.
const PAD_OPTION: GamepadButton = GamepadButton::North;
const PAD_ITEM: GamepadButton = GamepadButton::West;

#[derive(SystemParam)]
pub struct Devices<'w, 's> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    pads: Query<'w, 's, (Entity, &'static Gamepad)>,
}

impl Devices<'_, '_> {
    /// While F3 is held, letters open the tools of the debug mode and mean nothing else.
    pub(crate) fn letters_are_for_tools(&self) -> bool {
        self.keys.pressed(KeyCode::F3)
    }

    /// Ctrl and V, or Cmd and V on a Mac.
    pub(crate) fn is_paste(&self, key: &KeyboardInput) -> bool {
        let command = if cfg!(target_os = "macos") {
            [KeyCode::SuperLeft, KeyCode::SuperRight]
        } else {
            [KeyCode::ControlLeft, KeyCode::ControlRight]
        };
        let is_v = matches!(&key.logical_key, Key::Character(v) if v.eq_ignore_ascii_case("v"));
        is_v && key.state.is_pressed() && !key.repeat && self.keys.any_pressed(command)
    }

    /// A gamepad that is unplugged asks for nothing.
    pub fn read(&self, device: Device, driving: DrivingMode) -> Option<DriveInput> {
        let (steer, accelerate, brake, drift) = match device {
            Device::Keyboard(half) => {
                let Keys {
                    accelerate,
                    brake,
                    left,
                    right,
                    drift,
                    ..
                } = half.keys();
                let held = |key| self.keys.pressed(key);
                let steer = f32::from(held(right)) - f32::from(held(left));
                (steer, held(accelerate), held(brake), held(drift))
            }
            Device::Gamepad(pad) => {
                let (_, pad) = self.pads.get(pad).ok()?;
                (
                    pad.left_stick().x + pad.dpad().x,
                    pad.any_pressed(PAD_ACCELERATE),
                    pad.any_pressed(PAD_BRAKE),
                    pad.any_pressed(PAD_DRIFT),
                )
            }
        };
        Some(DriveInput {
            steer: Steer::new(steer),
            pedal: match driving {
                _ if brake => Pedal::Brake,
                DrivingMode::Automatic => Pedal::Accelerate,
                DrivingMode::Manual if accelerate => Pedal::Accelerate,
                DrivingMode::Manual => Pedal::Coast,
            },
            driving,
            drift: if drift { Button::Down } else { Button::Up },
            item: None,
        })
    }

    /// What every device asks, whoever holds it.
    pub(crate) fn read_all(&self) -> impl Iterator<Item = DriveInput> {
        let halves = [Half::Left, Half::Right].map(Device::Keyboard);
        let pads = self.pads.iter().map(|(pad, _)| Device::Gamepad(pad));
        let all = halves.into_iter().chain(pads);
        all.filter_map(|device| self.read(device, DrivingMode::Manual))
    }

    /// Devices whose drift button has just been pressed.
    pub fn joining(&self) -> Vec<Device> {
        self.pressing(
            |half| half.keys().drift,
            |pad| pad.any_just_pressed(PAD_DRIFT),
        )
    }

    /// Whether the drift button of this device is still down.
    pub(crate) fn is_held(&self, device: Device) -> bool {
        match device {
            Device::Keyboard(half) => self.keys.pressed(half.keys().drift),
            Device::Gamepad(pad) => {
                let pad = self.pads.get(pad);
                pad.is_ok_and(|(_, pad)| pad.any_pressed(PAD_DRIFT))
            }
        }
    }

    /// Devices whose item button has just been pressed.
    pub fn throwing(&self) -> Vec<Device> {
        self.pressing(|half| half.keys().item, |pad| pad.just_pressed(PAD_ITEM))
    }

    pub fn changing_option(&self) -> Vec<Device> {
        self.pressing(
            |half| half.keys().option,
            |pad| pad.just_pressed(PAD_OPTION),
        )
    }

    /// Whether the player of this device looks at the standings.
    pub fn standings(&self, device: Device) -> Button {
        let held = match device {
            Device::Keyboard(half) => self.keys.pressed(half.keys().standings),
            Device::Gamepad(pad) => {
                let pad = self.pads.get(pad);
                pad.is_ok_and(|(_, pad)| pad.pressed(PAD_OPTION))
            }
        };
        if held { Button::Down } else { Button::Up }
    }

    pub fn starting(&self) -> bool {
        self.keys.just_pressed(KeyCode::Enter) || self.any_pad_just_pressed(GamepadButton::Start)
    }

    /// The half of the keyboard with a key that has just been pressed.
    pub fn moving(&self) -> Option<Half> {
        [Half::Left, Half::Right].into_iter().find(|half| {
            let Keys {
                accelerate,
                brake,
                left,
                right,
                drift,
                option,
                // Tab turns the pages for both halves.
                standings: _,
                item: _,
            } = half.keys();
            self.keys
                .any_just_pressed([accelerate, brake, left, right, drift, option])
        })
    }

    pub fn leaving(&self) -> bool {
        self.keys.just_pressed(KeyCode::Escape) || self.any_pad_just_pressed(GamepadButton::Select)
    }

    fn any_pad_just_pressed(&self, button: GamepadButton) -> bool {
        self.pads.iter().any(|(_, pad)| pad.just_pressed(button))
    }

    fn pressing(
        &self,
        key: impl Fn(Half) -> KeyCode,
        button: impl Fn(&Gamepad) -> bool,
    ) -> Vec<Device> {
        let halves = [Half::Left, Half::Right].into_iter();
        let halves = halves
            .filter(|half| self.keys.just_pressed(key(*half)))
            .map(Device::Keyboard);
        let pads = self.pads.iter().filter(|(_, pad)| button(pad));
        halves
            .chain(pads.map(|(pad, _)| Device::Gamepad(pad)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input::ButtonState;

    use super::*;
    use crate::texts::Language;

    fn told_by(key_code: KeyCode, letter: &str) -> Option<Letters> {
        Letters::told_by(&KeyboardInput {
            key_code,
            logical_key: Key::Character(letter.into()),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        })
    }

    #[test]
    fn a_letter_tells_what_the_driving_keys_read() {
        assert_eq!(told_by(KeyCode::KeyW, "z"), Some(Letters::Zqsd));
        assert_eq!(told_by(KeyCode::KeyA, "Q"), Some(Letters::Zqsd));
        assert_eq!(told_by(KeyCode::KeyW, "W"), Some(Letters::Wasd));
        assert_eq!(told_by(KeyCode::KeyA, "a"), Some(Letters::Wasd));
        assert_eq!(told_by(KeyCode::KeyS, "s"), None);
        assert_eq!(told_by(KeyCode::KeyW, "ц"), None);
    }

    #[test]
    fn each_half_shows_the_keys_that_drive_it() {
        let texts = &Language::English.texts().lobby;
        let left = [Letters::Wasd, Letters::Zqsd].map(|letters| Half::Left.printed(letters, texts));
        assert_eq!(left, ["WASD", "ZQSD"]);
        let right = Half::Right.printed(Letters::Wasd, texts);
        assert_eq!(right, (texts.cap)(Cap::Arrows));
    }

    fn starts(key: Option<KeyCode>, button: Option<GamepadButton>) -> bool {
        let mut world = World::new();
        let mut keys = ButtonInput::default();
        key.into_iter().for_each(|key| keys.press(key));
        world.insert_resource(keys);
        let mut pad = Gamepad::default();
        if let Some(button) = button {
            pad.digital_mut().press(button);
        }
        world.spawn(pad);
        world
            .run_system_once(|devices: Devices| devices.starting())
            .unwrap()
    }

    #[test]
    fn only_enter_and_start_ask_for_a_race() {
        assert!(!starts(None, None));
        assert!(!starts(Some(KeyCode::Space), Some(GamepadButton::South)));
        assert!(starts(Some(KeyCode::Enter), None));
        assert!(starts(None, Some(GamepadButton::Start)));
    }
}
