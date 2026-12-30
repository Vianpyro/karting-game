use std::ops::Range;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use input::Button;
use protocol::pairing::{PhoneKey, Seat};
use sim::{Entrant, Player, Stance, Wish};
use track::{CupId, GRID_PLACES};

use crate::devices::{Acceleration, Device, Devices};
use crate::lobby::Pick;
use crate::paint::PLAYERS;
use crate::phones::Phones;
use crate::texts::LobbyTexts;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalPlayer {
    pub control: Control,
    pub wish: Wish,
    pub stance: Stance,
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

/// What someone acts with, who may have no player yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Controller {
    Device(Device),
    Phone(PhoneKey),
}

impl From<Controller> for Control {
    fn from(controller: Controller) -> Self {
        match controller {
            Controller::Device(device) => Self::Holding {
                device,
                acceleration: Acceleration::default(),
            },
            Controller::Phone(key) => Self::Phone(key),
        }
    }
}

impl From<Control> for Controller {
    fn from(control: Control) -> Self {
        match control {
            Control::Holding { device, .. } => Self::Device(device),
            Control::Phone(key) => Self::Phone(key),
        }
    }
}

impl Control {
    fn is_here(self) -> bool {
        matches!(self, Self::Holding { .. })
    }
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
    /// A full station ignores whoever comes. The first one gets back what this computer remembers.
    pub fn join(&mut self, device: Device, remembered: Wish) {
        self.add(Controller::Device(device).into(), remembered);
    }

    pub(crate) fn leave(&mut self, device: Device) {
        self.0.retain(|player| !player.holds(device));
    }

    pub(crate) fn holding(&self, device: Device) -> Option<usize> {
        self.0.iter().position(|player| player.holds(device))
    }

    /// This player is ready, or takes it back.
    pub(crate) fn change_mind(&mut self, player: usize) {
        if let Some(player) = self.0.get_mut(player) {
            player.stance = player.stance.other();
        }
    }

    /// Whoever votes is ready.
    pub(crate) fn vote(&mut self, player: usize, cup: &CupId) {
        if let Some(player) = self.0.get_mut(player) {
            player.stance = Stance::Voted(cup.clone());
        }
    }

    /// This player is ready without a vote, or takes it back.
    pub(crate) fn abstain(&mut self, player: usize) {
        if let Some(player) = self.0.get_mut(player) {
            player.stance = match player.stance {
                Stance::Ready => Stance::Preparing,
                Stance::Preparing | Stance::Voted(_) => Stance::Ready,
            };
        }
    }

    /// Everyone has to say it again before the next race.
    pub(crate) fn prepare(&mut self) {
        for player in &mut self.0 {
            player.stance = Stance::Preparing;
        }
    }

    /// Whoever acts plays when nobody else does.
    pub(crate) fn need_one(&mut self, controller: Controller, remembered: Wish) {
        if self.is_empty() {
            self.add(controller.into(), remembered);
        }
    }

    /// Phones play as long as they are connected.
    pub fn follow_phones(&mut self, connected: &[PhoneKey]) {
        self.0
            .retain(|p| !matches!(&p.control, Control::Phone(key) if !connected.contains(key)));
        for key in connected {
            if self.phone(*key).is_none() {
                self.add(Controller::Phone(*key).into(), Wish::default());
            }
        }
    }

    fn add(&mut self, control: Control, remembered: Wish) {
        if self.0.len() < GRID_PLACES {
            let is_first = control.is_here() && self.first_here().is_none();
            let wish = if is_first {
                remembered
            } else {
                Wish::default()
            };
            self.0.push(LocalPlayer {
                control,
                wish,
                stance: Stance::default(),
            });
        }
    }

    /// The first player who holds a device of this computer, whose choice it remembers.
    pub(crate) fn first_here(&self) -> Option<usize> {
        self.0.iter().position(|player| player.control.is_here())
    }

    pub(crate) fn controller(&self, player: usize) -> Option<Controller> {
        self.0.get(player).map(|player| player.control.into())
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

    /// What a phone shows of its place, among those its station has in the room, and whether it is
    /// the time to say that its player is ready.
    pub fn seat(
        &self,
        phone: PhoneKey,
        mut places: Range<usize>,
        may_say: impl Fn(usize) -> bool,
    ) -> Seat {
        let seated = |rank: usize| Some((rank, places.nth(rank)?, self.0.get(rank)?));
        let seated = self.phone(phone).and_then(seated);
        seated.map_or(Seat::Waiting, |(rank, place, player)| Seat::Playing {
            number: place as u8 + 1,
            color: color(place),
            readiness: may_say(rank).then(|| player.stance.readiness()),
        })
    }

    /// Who each one is on the grid, among the places of this station.
    pub(crate) fn entrants(&self, places: Range<usize>) -> Vec<(usize, Entrant)> {
        let players = places.zip(&self.0);
        players
            .map(|(place, player)| (place, player.wish.at(place)))
            .collect()
    }

    pub(crate) fn take(&mut self, player: usize, pick: Pick) {
        if let Some(player) = self.0.get_mut(player) {
            player.wish = pick.wished(player.wish);
        }
    }

    /// As the room knows them.
    pub fn players(&self) -> Vec<Player> {
        let players = self.0.iter().map(|player| Player {
            wish: player.wish,
            stance: player.stance.clone(),
        });
        players.collect()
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
    /// Whether one of the players does, for a picture that they share.
    pub(crate) fn anyone(&self) -> Button {
        let mut buttons = (0..self.players.len()).map(|player| self.standings(player));
        let held = buttons.find(|button| *button == Button::Down);
        held.unwrap_or_default()
    }

    pub fn standings(&self, player: usize) -> Button {
        match self.players.0.get(player).map(|player| player.control) {
            Some(Control::Holding { device, .. }) => match (self.devices.standings(device), device)
            {
                // Whoever has the keyboard alone uses the keys of both halves.
                (Button::Up, Device::Keyboard(half)) => {
                    let other = Device::Keyboard(half.other());
                    match self.players.holding(other) {
                        None => self.devices.standings(other),
                        Some(_) => Button::Up,
                    }
                }
                (button, _) => button,
            },
            Some(Control::Phone(key)) => {
                let phones = self.phones.as_ref();
                phones.map_or(Button::Up, |phones| phones.0.standings(key))
            }
            None => Button::Up,
        }
    }
}
