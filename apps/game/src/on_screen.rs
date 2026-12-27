//! Which race is drawn: the one that is driven, or the one seen behind the menu.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sim::{Body, Kart, KartId, Race};

use crate::lobby::demo::{Demo, Running};
use crate::lobby::preview::{Preview, Stills};
use crate::race::Driving;

#[derive(SystemParam)]
pub(crate) struct OnScreen<'w> {
    driving: Option<Res<'w, Driving>>,
    demo: Option<Res<'w, Demo>>,
    preview: Option<Res<'w, Preview>>,
    stills: Option<Res<'w, Stills>>,
}

#[derive(Clone, Copy)]
pub(crate) enum Seen<'a> {
    Race(&'a Driving),
    Demo(&'a Running),
}

impl OnScreen<'_> {
    pub(crate) fn seen(&self) -> Option<Seen<'_>> {
        if let Some(driving) = &self.driving {
            return Some(Seen::Race(driving));
        }
        let is_playing = self.preview.as_ref().is_some_and(|p| p.is_playing());
        let is_posing = self.stills.as_ref().is_some_and(|s| s.are_posing());
        let running = self.demo.as_ref()?.running()?;
        (is_playing || is_posing).then_some(Seen::Demo(running))
    }
}

impl Seen<'_> {
    pub(crate) fn race(&self) -> &Race {
        match self {
            Self::Race(driving) => driving.race(),
            Self::Demo(demo) => demo.race(),
        }
    }

    /// `t` goes from 0, the previous tick, to 1, the current one.
    pub(crate) fn between(&self, t: f32) -> Vec<(KartId, &Kart, Body)> {
        match self {
            Self::Race(driving) => driving.between(t),
            Self::Demo(demo) => demo.between(t),
        }
    }
}
