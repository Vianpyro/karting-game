//! Turns keys, buttons and sticks into what a driver asks of a kart.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use input::{Button, DriveInput, Pedal, Steer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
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

impl Device {
    pub fn name(self) -> &'static str {
        match self {
            Self::Keyboard(Half::Left) => "clavier, moitié gauche",
            Self::Keyboard(Half::Right) => "clavier, moitié droite",
            Self::Gamepad(_) => "manette",
        }
    }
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
const PAD_OPTION: GamepadButton = GamepadButton::North;

#[derive(SystemParam)]
pub struct Devices<'w, 's> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    pads: Query<'w, 's, (Entity, &'static Gamepad)>,
}

impl Devices<'_, '_> {
    /// A gamepad that is unplugged asks for nothing.
    pub fn read(&self, device: Device, acceleration: Acceleration) -> DriveInput {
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
                let Ok((_, pad)) = self.pads.get(pad) else {
                    return DriveInput::default();
                };
                (
                    pad.left_stick().x + pad.dpad().x,
                    pad.any_pressed(PAD_ACCELERATE),
                    pad.any_pressed(PAD_BRAKE),
                    pad.any_pressed(PAD_DRIFT),
                )
            }
        };
        DriveInput {
            steer: Steer::new(steer),
            pedal: match acceleration {
                _ if brake => Pedal::Brake,
                Acceleration::Automatic => Pedal::Accelerate,
                Acceleration::Manual if accelerate => Pedal::Accelerate,
                Acceleration::Manual => Pedal::Coast,
            },
            drift: if drift { Button::Down } else { Button::Up },
            item: None,
        }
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

    pub fn starting(&self) -> bool {
        self.keys.just_pressed(KeyCode::Enter) || self.any_pad_just_pressed(GamepadButton::Start)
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
    use super::*;

    #[test]
    fn devices_have_names_that_differ() {
        let halves = [Half::Left, Half::Right].map(Device::Keyboard);
        let [left, right] = halves.map(Device::name);
        let gamepad = Device::Gamepad(Entity::PLACEHOLDER).name();
        assert!(left != right && right != gamepad && gamepad != left);
    }
}
