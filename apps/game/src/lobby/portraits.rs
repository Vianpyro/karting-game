//! Pictures of what the players of the room drive and who they are, for their list and for the tile
//! of the garage.

use std::time::Duration;

use bevy::prelude::*;
use sim::Entrant;

use super::people::People;
use crate::scenery::turntable::{Framing, Turntable};
use crate::settings::Settings;

/// In hundredths of the smaller side of the window.
pub(super) const SIZE: Vec2 = Vec2::new(8.0, 6.0);
/// Someone who looks through a shelf gets one picture, not one for each kart they pass.
const SETTLES: Duration = Duration::from_millis(300);

/// Who the pictures are about.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Party {
    /// The first player of this screen, or whoever would come. They are one of the others.
    pub(super) own: usize,
    /// By their numbers.
    pub(super) all: Vec<(usize, Entrant)>,
}

impl Party {
    /// In front of this one, for a picture or since a moment.
    pub(super) fn table(&self, place: usize, turns: Option<Duration>) -> Option<Turntable> {
        let (_, entrant) = self.all.iter().find(|(one, _)| *one == place)?;
        Some(Turntable {
            place,
            vehicle: entrant.vehicle,
            framing: Framing::Kart,
            turns,
        })
    }
}

/// The party as it is now, and since when.
#[derive(Default, Resource)]
pub(super) struct Gathered {
    pub(super) party: Party,
    since: Duration,
}

impl Gathered {
    pub(super) fn is_settled(&self, now: Duration) -> bool {
        now.saturating_sub(self.since) >= SETTLES
    }
}

pub(super) fn gather(
    people: People,
    settings: Res<Settings>,
    time: Res<Time<Real>>,
    mut gathered: ResMut<Gathered>,
) {
    let party = people.party(settings.mine);
    if party != gathered.party {
        *gathered = Gathered {
            party,
            since: time.elapsed(),
        };
    }
}

#[derive(Default, Resource)]
pub(crate) struct Album {
    /// On the last pictures, or on those that are being taken.
    pub(super) party: Party,
    pub(super) portraits: Vec<(usize, Handle<Image>)>,
}

impl Album {
    /// Nothing is seen until there is a picture.
    pub(super) fn portrait(&self, place: usize) -> ImageNode {
        let found = self.portraits.iter().find(|(one, _)| *one == place);
        found.map_or(ImageNode::solid_color(Color::NONE), |(_, picture)| {
            ImageNode::new(picture.clone())
        })
    }
}

/// Shows the player who has this number.
#[derive(Component)]
pub(super) struct Likeness(pub(super) usize);

pub(super) fn frame(album: Res<Album>, mut likenesses: Query<(&Likeness, &mut ImageNode)>) {
    if !album.is_changed() {
        return;
    }
    for (Likeness(place), mut shown) in &mut likenesses {
        *shown = album.portrait(*place);
    }
}
