//! Which race is drawn: the one that is driven, or the one seen behind the menu.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sim::{Body, Kart, KartId, Race};

use crate::lobby::demo::{Demo, Running};
use crate::lobby::garage::Shelf;
use crate::lobby::preview::{Preview, Stills, Subject};
use crate::race::Driving;

#[derive(SystemParam)]
pub(crate) struct OnScreen<'w> {
    driving: Option<Res<'w, Driving>>,
    demo: Option<Res<'w, Demo>>,
    preview: Option<Res<'w, Preview>>,
    stills: Option<Res<'w, Stills>>,
    shelf: Option<Res<'w, Shelf>>,
}

#[derive(Clone, Copy)]
pub(crate) enum Seen<'a> {
    Race(&'a Driving),
    Demo(&'a Running),
    /// At rest on the grid, with the engine of the first kart in sight.
    Showroom(&'a Race),
    /// The vehicles that players choose from, at rest too.
    Shelf(&'a Race),
}

impl OnScreen<'_> {
    pub(crate) fn seen(&self) -> Option<Seen<'_>> {
        if let Some(driving) = &self.driving {
            return Some(Seen::Race(driving));
        }
        if let Some(Shelf::Open { race, .. }) = self.shelf.as_deref() {
            return Some(Seen::Shelf(race));
        }
        let playing = self.preview.as_ref().and_then(|preview| preview.subject());
        let posing = self.stills.as_ref().and_then(|stills| stills.subject());
        let running = self.demo.as_ref()?.running()?;
        Some(match playing.or(posing)? {
            Subject::Race => Seen::Demo(running),
            Subject::Engine => Seen::Showroom(running.at_rest()),
            // They are on the shelf, as soon as it is open.
            Subject::Party => return None,
        })
    }
}

impl Seen<'_> {
    pub(crate) fn race(&self) -> &Race {
        match self {
            Self::Race(driving) => driving.race(),
            Self::Demo(demo) => demo.race(),
            Self::Showroom(race) | Self::Shelf(race) => race,
        }
    }

    /// `t` goes from 0, the previous tick, to 1, the current one.
    pub(crate) fn between(&self, t: f32) -> Vec<(KartId, &Kart, Body)> {
        match self {
            Self::Race(driving) => driving.between(t),
            Self::Demo(demo) => demo.between(t),
            Self::Showroom(race) | Self::Shelf(race) => race
                .karts()
                .map(|(id, kart)| (id, kart, *kart.body()))
                .collect(),
        }
    }
}
