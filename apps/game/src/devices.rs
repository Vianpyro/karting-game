//! Turns keys, buttons and sticks into what a driver asks of a kart.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use input::{Button, DriveInput, Pedal, Steer};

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Acceleration {
    #[default]
    Automatic,
    Manual,
}

/// Positions on the keyboard, whatever is printed on the keys.
struct Keys {
    accelerate: KeyCode,
    brake: KeyCode,
    left: KeyCode,
    right: KeyCode,
    drift: KeyCode,
    option: KeyCode,
}

impl Half {
    const fn keys(self) -> Keys {
        match self {
            Self::Left => Keys {
                accelerate: KeyCode::KeyW,
                brake: KeyCode::KeyS,
                left: KeyCode::KeyA,
                right: KeyCode::KeyD,
                drift: KeyCode::Space,
                option: KeyCode::KeyE,
            },
            Self::Right => Keys {
                accelerate: KeyCode::ArrowUp,
                brake: KeyCode::ArrowDown,
                left: KeyCode::ArrowLeft,
                right: KeyCode::ArrowRight,
                drift: KeyCode::ShiftRight,
                option: KeyCode::ControlRight,
            },
        }
    }
}

const PAD_ACCELERATE: [GamepadButton; 2] = [GamepadButton::South, GamepadButton::RightTrigger2];
const PAD_BRAKE: [GamepadButton; 2] = [GamepadButton::East, GamepadButton::LeftTrigger2];
const PAD_DRIFT: [GamepadButton; 2] = [GamepadButton::RightTrigger, GamepadButton::LeftTrigger];
/// The acceleration in the lobby, and the standings in a race.
const PAD_OPTION: GamepadButton = GamepadButton::North;

#[derive(SystemParam)]
pub struct Devices<'w, 's> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    pads: Query<'w, 's, (Entity, &'static Gamepad)>,
}

impl Devices<'_, '_> {
    /// A gamepad that is unplugged asks for nothing.
    pub fn read(&self, device: Device, acceleration: Acceleration) -> Option<DriveInput> {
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
            pedal: match acceleration {
                _ if brake => Pedal::Brake,
                Acceleration::Automatic => Pedal::Accelerate,
                Acceleration::Manual if accelerate => Pedal::Accelerate,
                Acceleration::Manual => Pedal::Coast,
            },
            drift: if drift { Button::Down } else { Button::Up },
            item: None,
        })
    }

    /// Devices whose drift button has just been pressed.
    pub fn joining(&self) -> Vec<Device> {
        self.pressing(
            |half| half.keys().drift,
            |pad| pad.any_just_pressed(PAD_DRIFT),
        )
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
            Device::Keyboard(half) => self.keys.pressed(half.keys().option),
            Device::Gamepad(pad) => {
                let pad = self.pads.get(pad);
                pad.is_ok_and(|(_, pad)| pad.pressed(PAD_OPTION))
            }
        };
        if held { Button::Down } else { Button::Up }
    }

    pub fn starting(&self) -> bool {
        self.starter(Half::default()).is_some()
    }

    /// What asks for the race. Enter belongs to no half, so the keyboard answers with this one.
    pub fn starter(&self, half: Half) -> Option<Device> {
        let pads = self.pads.iter();
        let mut pads = pads.filter(|(_, pad)| pad.just_pressed(GamepadButton::Start));
        let keyboard = self.keys.just_pressed(KeyCode::Enter);
        keyboard
            .then_some(Device::Keyboard(half))
            .or_else(|| pads.next().map(|(pad, _)| Device::Gamepad(pad)))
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
            } = half.keys();
            self.keys
                .any_just_pressed([accelerate, brake, left, right, drift, option])
        })
    }

    /// How many karts are added to the next race, or removed from it.
    pub fn resizing(&self) -> isize {
        let pressed = |key, button| {
            isize::from(self.keys.just_pressed(key) || self.any_pad_just_pressed(button))
        };
        pressed(KeyCode::ArrowUp, GamepadButton::DPadUp)
            - pressed(KeyCode::ArrowDown, GamepadButton::DPadDown)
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

    use super::*;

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
