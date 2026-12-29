//! What a race is chosen from, and what was chosen last.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use track::{Catalog, CatalogError, Cup, CupId, Drafts};

use crate::settings::Settings;

/// What the next race is. Each mode has its own steps, so a mode never comes with a wrong one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum Choice {
    GrandPrix { cup: CupId },
}

/// Which steps a player goes through before a race.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource)]
pub enum Steps {
    /// Those that offer something to choose.
    #[default]
    OnlyChoices,
    /// Those with a single card too, and with what is not finished. For whoever makes the game.
    All,
}

impl Steps {
    fn drafts(self) -> Drafts {
        match self {
            Self::OnlyChoices => Drafts::Left,
            Self::All => Drafts::Kept,
        }
    }
}

/// What can be raced on, and what is.
#[derive(Clone, Debug, Resource)]
pub struct Offer {
    catalog: Catalog,
    pub(crate) steps: Steps,
    /// Of the catalogue.
    cup: usize,
}

impl Offer {
    pub fn new(catalog: Catalog, steps: Steps, last: Option<&Choice>) -> Self {
        let kept = last.and_then(|Choice::GrandPrix { cup }| {
            catalog.cups().position(|listed| listed.id == *cup)
        });
        Self {
            cup: kept.unwrap_or_default(),
            catalog,
            steps,
        }
    }

    pub(crate) fn cups(&self) -> impl Iterator<Item = &Cup> {
        self.catalog.cups()
    }

    /// Where the chosen one is among them.
    pub(crate) fn chosen(&self) -> usize {
        self.cup
    }

    pub(crate) fn choose(&mut self, cup: usize) {
        if cup < self.cups().count() {
            self.cup = cup;
        }
    }

    /// Shows what the room races on.
    pub(crate) fn follow(&mut self, cup: &CupId) {
        let place = self.cups().position(|listed| listed.id == *cup);
        self.cup = place.unwrap_or(self.cup);
    }

    pub(crate) fn cup(&self) -> &Cup {
        self.cups().nth(self.cup).unwrap_or(self.catalog.first())
    }

    pub(crate) fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub(crate) fn choice(&self) -> Choice {
        Choice::GrandPrix {
            cup: self.cup().id.clone(),
        }
    }
}

/// Reads what the game has, unless it was done.
pub(crate) fn read_catalogue(world: &mut World) {
    if world.contains_resource::<Offer>() {
        return;
    }
    let steps = *world.get_resource_or_init::<Steps>();
    let last = world.get_resource::<Settings>();
    let last = last.and_then(|settings| settings.last.as_ref());
    match read(steps, last) {
        Ok(offer) => world.insert_resource(offer),
        Err(e) => error!("there is no track to race on: {e}"),
    }
}

pub(crate) fn read(steps: Steps, last: Option<&Choice>) -> Result<Offer, CatalogError> {
    let catalog = Catalog::of_the_game(steps.drafts())?;
    Ok(Offer::new(catalog, steps, last))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const HOUSE: &str = include_str!("../../../tracks/house.toml");

    /// A game with this many cups. The second one is a draft, and the third has two tracks.
    pub(crate) fn offer_of(cups: usize, steps: Steps) -> Offer {
        offer_named(cups, steps, |n| [format!("Cup {n}"), format!("Coupe {n}")])
    }

    /// Each cup has a name in English, then in French.
    pub(crate) fn offer_named(
        cups: usize,
        steps: Steps,
        name: impl Fn(usize) -> [String; 2],
    ) -> Offer {
        let tracks: Vec<_> = (0..=cups).map(|n| format!("t{n}")).collect();
        let cups = (0..cups).map(|n| {
            let named = |id: &str| format!("id = \"{id}\", name = {{ en = \"The {id}\", fr = \"La {id}\" }}");
            let more = if n == 2 { &tracks[cups..] } else { &[] };
            let held = [&tracks[n..=n], more].concat();
            let [en, fr] = name(n);
            let held: Vec<_> = held.iter().map(|id| format!("{{ {} }}", named(id))).collect();
            format!(
                "[[cups]]\nid = \"c{n}\"\nname = {{ en = \"{en}\", fr = \"{fr}\" }}\ndraft = {}\ntracks = [{}]\n",
                n == 1,
                held.join(", ")
            )
        });
        let roads: Vec<_> = tracks.iter().map(|id| format!("# {id}\n{HOUSE}")).collect();
        let files = tracks.iter().zip(&roads);
        let files: Vec<_> = files
            .map(|(id, road)| (id.as_str(), road.as_str()))
            .collect();
        let source: String = cups.collect();
        Offer::new(
            Catalog::parse(&source, &files, Drafts::Kept).unwrap(),
            steps,
            None,
        )
    }

    #[test]
    fn the_last_choice_is_found_again_and_a_lost_one_gives_the_first() {
        let mut offer = offer_of(4, Steps::OnlyChoices);
        assert_eq!(offer.chosen(), 0);
        offer.choose(2);
        assert_eq!(offer.cup().id, offer.cups().nth(2).unwrap().id);
        offer.choose(9);
        assert_eq!(offer.chosen(), 2);
        let last = offer.choice();
        let again = |cups| {
            let catalog = offer_of(cups, Steps::All).catalog;
            Offer::new(catalog, Steps::All, Some(&last)).chosen()
        };
        assert_eq!((again(3), again(2)), (2, 0));
    }

    #[test]
    fn the_game_has_something_to_race_on() {
        for steps in [Steps::OnlyChoices, Steps::All] {
            let offer = read(steps, None).unwrap();
            assert!(authority::Courses::of(offer.catalog()).is_ok());
        }
    }
}
