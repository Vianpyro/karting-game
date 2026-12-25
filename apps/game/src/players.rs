use std::ops::Range;

use bevy::prelude::*;
use protocol::pairing::{PhoneKey, Seat};
use track::GRID_PLACES;

use crate::devices::{Acceleration, Device};
use crate::paint::PLAYERS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalPlayer {
    Holding {
        device: Device,
        acceleration: Acceleration,
    },
    /// The page of the phone knows how its player accelerates.
    Phone(PhoneKey),
}

impl LocalPlayer {
    /// What this player holds.
    pub fn controller(&self) -> &'static str {
        match self {
            Self::Holding { device, .. } => device.name(),
            Self::Phone(_) => "téléphone",
        }
    }
}

/// At most one player per device or phone, and as many as a grid holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Resource)]
pub struct LocalPlayers(Vec<LocalPlayer>);

impl LocalPlayers {
    /// The player of this device joins, or leaves if they were there. A full station ignores them.
    pub fn toggle(&mut self, device: Device) {
        let theirs =
            |p: &LocalPlayer| matches!(p, LocalPlayer::Holding { device: d, .. } if *d == device);
        if let Some(place) = self.0.iter().position(theirs) {
            self.0.remove(place);
        } else {
            self.join(LocalPlayer::Holding {
                device,
                acceleration: Acceleration::default(),
            });
        }
    }

    /// Phones play as long as they are connected.
    pub fn follow_phones(&mut self, connected: &[PhoneKey]) {
        self.0
            .retain(|p| !matches!(p, LocalPlayer::Phone(key) if !connected.contains(key)));
        for key in connected {
            let player = LocalPlayer::Phone(*key);
            if !self.0.contains(&player) {
                self.join(player);
            }
        }
    }

    fn join(&mut self, player: LocalPlayer) {
        if self.0.len() < GRID_PLACES {
            self.0.push(player);
        }
    }

    pub fn change_acceleration(&mut self, changing: Device) {
        for player in &mut self.0 {
            if let LocalPlayer::Holding {
                device,
                acceleration,
            } = player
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
        let place = self.0.iter().position(|p| *p == LocalPlayer::Phone(phone));
        let place = place.and_then(|place| places.nth(place));
        place.map_or(Seat::Waiting, |place| Seat::Playing {
            number: place as u8 + 1,
            color: PLAYERS[place].to_srgba().to_u8_array_no_alpha(),
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_player_is_told_by_what_they_hold() {
        let mut players = LocalPlayers::default();
        let device = Device::Gamepad(Entity::PLACEHOLDER);
        players.toggle(device);
        players.follow_phones(&[PhoneKey::new([1; 16])]);
        let told: Vec<_> = players.iter().map(LocalPlayer::controller).collect();
        assert_eq!(told, [device.name(), "téléphone"]);
    }
}
