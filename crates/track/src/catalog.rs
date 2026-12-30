//! Which tracks the game has, and in which cups.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const SOURCE: &str = include_str!("../../../tracks/catalog.toml");
/// Every track file of the game, by its id.
const FILES: [(&str, &str); 4] = [
    ("house", include_str!("../../../tracks/house.toml")),
    ("coaster", include_str!("../../../tracks/coaster.toml")),
    ("stairs", include_str!("../../../tracks/stairs.toml")),
    ("kitchen", include_str!("../../../tracks/kitchen.toml")),
];

/// Never changes, unlike a name, since computers keep it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CupId(String);

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrackId(String);

impl fmt::Display for TrackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// In each language of the game.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Name {
    pub en: String,
    pub fr: String,
}

/// Whether players have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    Public,
    Draft,
}

/// What to do with what players do not have yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drafts {
    Left,
    Kept,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cup {
    pub id: CupId,
    pub name: Name,
    pub release: Release,
    first: Entry,
    others: Vec<Entry>,
}

/// A track of a cup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: TrackId,
    pub name: Name,
    pub release: Release,
    /// What the track file holds.
    pub source: String,
}

/// Has at least one cup, and each cup at least one track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog {
    first: Cup,
    others: Vec<Cup>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum CatalogError {
    #[error("unreadable catalogue: {0}")]
    Syntax(String),
    #[error("{0} is there twice")]
    Repeated(String),
    #[error("the track {0} has no file")]
    NoFile(String),
    #[error("the cup {0} has no track")]
    EmptyCup(String),
    #[error("there is nothing to play")]
    Empty,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Listed {
    cups: Vec<ListedCup>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListedCup {
    id: CupId,
    name: Name,
    #[serde(default)]
    draft: bool,
    tracks: Vec<ListedTrack>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListedTrack {
    id: TrackId,
    name: Name,
    #[serde(default)]
    draft: bool,
}

impl Catalog {
    /// Those of the game.
    pub fn of_the_game(drafts: Drafts) -> Result<Self, CatalogError> {
        Self::parse(SOURCE, &FILES, drafts)
    }

    /// `files` are the track files, by their ids. A cup left without a track is left out.
    pub fn parse(
        source: &str,
        files: &[(&str, &str)],
        drafts: Drafts,
    ) -> Result<Self, CatalogError> {
        let listed: Listed =
            toml::from_str(source).map_err(|e| CatalogError::Syntax(e.message().to_owned()))?;
        let cups = &listed.cups;
        check_unique(cups.iter().map(|cup| &cup.id.0))?;
        check_unique(cups.iter().flat_map(|cup| &cup.tracks).map(|t| &t.id.0))?;
        if let Some(empty) = cups.iter().find(|cup| cup.tracks.is_empty()) {
            return Err(CatalogError::EmptyCup(empty.id.0.clone()));
        }
        let is_kept = |release| release == Release::Public || drafts == Drafts::Kept;
        let mut kept = Vec::new();
        for cup in listed.cups {
            let tracks: Result<Vec<_>, _> = cup.tracks.into_iter().map(|t| t.find(files)).collect();
            let mut tracks = tracks?.into_iter().filter(|track| is_kept(track.release));
            let release = release(cup.draft);
            if let Some(first) = tracks.next().filter(|_| is_kept(release)) {
                kept.push(Cup {
                    id: cup.id,
                    name: cup.name,
                    release,
                    first,
                    others: tracks.collect(),
                });
            }
        }
        let mut kept = kept.into_iter();
        Ok(Self {
            first: kept.next().ok_or(CatalogError::Empty)?,
            others: kept.collect(),
        })
    }

    pub fn first(&self) -> &Cup {
        &self.first
    }

    pub fn cups(&self) -> impl Iterator<Item = &Cup> {
        std::iter::once(&self.first).chain(&self.others)
    }
}

impl Cup {
    pub fn first(&self) -> &Entry {
        &self.first
    }

    pub fn tracks(&self) -> impl Iterator<Item = &Entry> {
        std::iter::once(&self.first).chain(&self.others)
    }
}

impl ListedTrack {
    fn find(self, files: &[(&str, &str)]) -> Result<Entry, CatalogError> {
        let file = files.iter().find(|(id, _)| *id == self.id.0);
        let (_, source) = file.ok_or_else(|| CatalogError::NoFile(self.id.0.clone()))?;
        Ok(Entry {
            source: (*source).into(),
            id: self.id,
            name: self.name,
            release: release(self.draft),
        })
    }
}

fn release(is_draft: bool) -> Release {
    if is_draft {
        Release::Draft
    } else {
        Release::Public
    }
}

fn check_unique<'a>(ids: impl Iterator<Item = &'a String>) -> Result<(), CatalogError> {
    let mut seen = Vec::new();
    for id in ids {
        if seen.contains(&id) {
            return Err(CatalogError::Repeated(id.clone()));
        }
        seen.push(id);
    }
    Ok(())
}
