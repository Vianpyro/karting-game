use bevy::prelude::*;
use sim::GridSize;
use track::GRID_PLACES;

use crate::devices::{Acceleration, Device};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalPlayer {
    pub device: Device,
    pub acceleration: Acceleration,
}

/// At most one player per device, and as many as a grid holds.
#[derive(Clone, Debug, Default, Resource)]
pub struct LocalPlayers(Vec<LocalPlayer>);

impl LocalPlayers {
    /// The player of this device joins, or leaves if they were there. A full station ignores them.
    pub fn toggle(&mut self, device: Device) {
        if let Some(place) = self.0.iter().position(|p| p.device == device) {
            self.0.remove(place);
        } else if self.0.len() < GRID_PLACES {
            self.0.push(LocalPlayer {
                device,
                acceleration: Acceleration::default(),
            });
        }
    }

    pub fn change_acceleration(&mut self, device: Device) {
        for player in self.0.iter_mut().filter(|p| p.device == device) {
            player.acceleration = match player.acceleration {
                Acceleration::Automatic => Acceleration::Manual,
                Acceleration::Manual => Acceleration::Automatic,
            };
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &LocalPlayer> {
        self.0.iter()
    }

    /// None while nobody has joined.
    pub fn grid(&self) -> Option<GridSize> {
        GridSize::new(self.0.len())
    }
}
