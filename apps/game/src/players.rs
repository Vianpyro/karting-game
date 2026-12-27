use std::ops::Range;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use input::Button;
use protocol::pairing::{PhoneKey, Seat};
use sim::Vehicle;
use track::GRID_PLACES;

use crate::devices::{Acceleration, Device, Devices};
use crate::paint::PLAYERS;
use crate::phones::Phones;
use crate::texts::LobbyTexts;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalPlayer {
    pub control: Control,
    pub vehicle: Vehicle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Holding {
        device: Device,
        acceleration: Acceleration,
    },
    /// The page of the phone knows how its player accelerates.
    Phone(PhoneKey),
}

impl LocalPlayer {
    pub(crate) fn holds(&self, device: Device) -> bool {
        matches!(self.control, Control::Holding { device: held, .. } if held == device)
    }

    /// What this player holds.
    pub fn controller(&self, texts: &LobbyTexts) -> &'static str {
        match self.control {
            Control::Holding { device, .. } => (texts.device)(device),
            Control::Phone(_) => texts.phone,
        }
    }
}

/// Of a kart, as phones are told.
pub(crate) fn color(kart: usize) -> [u8; 3] {
    PLAYERS[kart].to_srgba().to_u8_array_no_alpha()
}

/// At most one player per device or phone, and as many as a grid holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Resource)]
pub struct LocalPlayers(Vec<LocalPlayer>);

impl LocalPlayers {
    /// The player of this device joins, or leaves if they were there. A full station ignores them.
    pub fn toggle(&mut self, device: Device) {
        if let Some(place) = self.0.iter().position(|p| p.holds(device)) {
            self.0.remove(place);
        } else {
            self.join(Control::Holding {
                device,
                acceleration: Acceleration::default(),
            });
        }
    }

    /// Phones play as long as they are connected.
    pub fn follow_phones(&mut self, connected: &[PhoneKey]) {
        self.0
            .retain(|p| !matches!(&p.control, Control::Phone(key) if !connected.contains(key)));
        for key in connected {
            if self.phone(*key).is_none() {
                self.join(Control::Phone(*key));
            }
        }
    }

    fn join(&mut self, control: Control) {
        let place = self.0.len();
        if place < GRID_PLACES {
            // Friends have different ones even if nobody chooses.
            let vehicle = Vehicle::of_place(place);
            self.0.push(LocalPlayer { control, vehicle });
        }
    }

    pub(crate) fn phone(&self, key: PhoneKey) -> Option<usize> {
        let mut players = self.0.iter();
        players.position(|p| p.control == Control::Phone(key))
    }

    pub fn change_acceleration(&mut self, changing: Device) {
        for player in &mut self.0 {
            if let Control::Holding {
                device,
                acceleration,
            } = &mut player.control
                && *device == changing
            {
                *acceleration = match acceleration {
                    Acceleration::Automatic => Acceleration::Manual,
                    Acceleration::Manual => Acceleration::Automatic,
                };
            }
        }
    }

    /// What a phone shows of its place, among those its station has in the room.
    pub fn seat(&self, phone: PhoneKey, mut places: Range<usize>) -> Seat {
        let place = self.phone(phone).and_then(|place| places.nth(place));
        place.map_or(Seat::Waiting, |place| Seat::Playing {
            number: place as u8 + 1,
            color: color(place),
        })
    }

    pub(crate) fn vehicle(&self, place: usize) -> Option<Vehicle> {
        self.0.get(place).map(|player| player.vehicle)
    }

    pub(crate) fn take(&mut self, place: usize, vehicle: Vehicle) {
        if let Some(player) = self.0.get_mut(place) {
            player.vehicle = vehicle;
        }
    }

    /// What each one drives.
    pub fn vehicles(&self) -> Vec<Vehicle> {
        self.0.iter().map(|player| player.vehicle).collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = &LocalPlayer> {
        self.0.iter()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Who looks at the standings, whatever they hold.
#[derive(SystemParam)]
pub struct Looking<'w, 's> {
    devices: Devices<'w, 's>,
    phones: Option<Res<'w, Phones>>,
    players: Res<'w, LocalPlayers>,
}

impl Looking<'_, '_> {
    pub fn standings(&self, player: usize) -> Button {
        match self.players.0.get(player).map(|player| player.control) {
            Some(Control::Holding { device, .. }) => self.devices.standings(device),
            Some(Control::Phone(key)) => {
                let phones = self.phones.as_ref();
                phones.map_or(Button::Up, |phones| phones.0.standings(key))
            }
            None => Button::Up,
        }
    }
}
