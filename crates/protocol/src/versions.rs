//! What a server tells of itself and of the releases, to games of any version.

use semver::Version;
use serde::{Deserialize, Serialize};

/// The path never changes, since a game asks before it knows the version of the server.
pub const PATH: &str = "/versions";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Versions {
    /// Of the server. None for one that was built without a number.
    pub server: Option<Version>,
    /// The [`crate::invitation::VERSION`] of its rooms.
    pub room: u8,
    /// The newest release, as far as the server knows.
    pub latest: Option<Version>,
}

impl Versions {
    /// The newest release, if it comes after this one.
    pub fn update_of(&self, game: &str) -> Option<&Version> {
        let game: Version = game.parse().ok()?;
        self.latest.as_ref().filter(|latest| **latest > game)
    }
}
