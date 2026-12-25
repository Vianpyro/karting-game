//! Where the debug mode writes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::Resource;
use directories::ProjectDirs;

use super::preferences::Preferences;

#[derive(Clone, Debug, Resource)]
pub struct Folders {
    preferences: PathBuf,
    reports: PathBuf,
}

/// What reading the preferences gave.
#[derive(Debug)]
pub enum Read {
    Found(Preferences),
    Missing,
    /// Kept under another name, with the reason.
    Unusable(String),
}

impl Folders {
    /// None when the system does not say where the player's files go.
    pub fn of_the_player() -> Option<Self> {
        let all = ProjectDirs::from("", "", "karting")?;
        Some(Self {
            preferences: all.config_dir().join("debug.toml"),
            reports: all.data_local_dir().join("rapports"),
        })
    }

    pub fn under(folder: &Path) -> Self {
        Self {
            preferences: folder.join("debug.toml"),
            reports: folder.join("rapports"),
        }
    }

    pub fn reports(&self) -> &Path {
        &self.reports
    }

    pub fn read_preferences(&self) -> Read {
        let text = match fs::read_to_string(&self.preferences) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Read::Missing,
            Err(e) => return Read::Unusable(e.to_string()),
        };
        match Preferences::from_text(&text) {
            Ok(preferences) => Read::Found(preferences),
            Err(e) => {
                let kept = self.preferences.with_extension("toml.illisible");
                match fs::rename(&self.preferences, &kept) {
                    Ok(()) => Read::Unusable(format!("{e}\nkept as {}", kept.display())),
                    Err(moving) => Read::Unusable(format!("{e}\n{moving}")),
                }
            }
        }
    }

    pub fn write_preferences(&self, preferences: &Preferences) -> io::Result<()> {
        let text = preferences.to_text().map_err(io::Error::other)?;
        if let Some(folder) = self.preferences.parent() {
            fs::create_dir_all(folder)?;
        }
        // A crash while writing leaves the previous file.
        let new = self.preferences.with_extension("toml.nouveau");
        fs::write(&new, text)?;
        fs::rename(new, &self.preferences)
    }

    /// Writes all the files of a report in a new folder, or nothing.
    pub fn write_report(&self, name: &str, files: &[(&str, &[u8])]) -> io::Result<PathBuf> {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let milliseconds = since.map_or(0, |t| t.as_millis());
        let folder = self.reports.join(format!("{name}-{milliseconds}"));
        let new = folder.with_extension("nouveau");
        fs::create_dir_all(&new)?;
        let written = files
            .iter()
            .try_for_each(|(name, content)| fs::write(new.join(name), content))
            .and_then(|()| fs::rename(&new, &folder));
        if let Err(e) = written {
            let _ = fs::remove_dir_all(&new);
            return Err(e);
        }
        Ok(folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debug::tool::Profile;

    /// Removed at the end of the test.
    struct Temporary(PathBuf);

    impl Temporary {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("karting-{name}-{}", std::process::id()));
            Self(folder)
        }
    }

    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn preferences_survive_and_a_broken_file_is_kept() -> io::Result<()> {
        let temporary = Temporary::new("preferences");
        let folders = Folders::under(&temporary.0);
        assert!(matches!(folders.read_preferences(), Read::Missing));
        let mut preferences = Preferences::default();
        preferences.apply(Profile::Performance);
        folders.write_preferences(&preferences)?;
        assert!(matches!(folders.read_preferences(), Read::Found(p) if p == preferences));

        fs::write(&folders.preferences, "outils = ")?;
        assert!(matches!(folders.read_preferences(), Read::Unusable(_)));
        assert!(matches!(folders.read_preferences(), Read::Missing));
        let kept = temporary.0.join("debug.toml.illisible");
        assert_eq!(fs::read_to_string(kept)?, "outils = ");
        Ok(())
    }

    #[test]
    fn a_report_is_written_whole_or_not_at_all() -> io::Result<()> {
        let temporary = Temporary::new("report");
        let folders = Folders::under(&temporary.0);
        let folder = folders.write_report("rapport", &[("a.txt", b"1"), ("b.txt", b"2")])?;
        assert_eq!(fs::read(folder.join("b.txt"))?, b"2");
        assert_eq!(folder.parent(), Some(folders.reports()));

        assert!(
            folders
                .write_report("x", &[("a", b"1"), ("no/b", b"2")])
                .is_err()
        );
        assert_eq!(fs::read_dir(folders.reports())?.count(), 1);
        Ok(())
    }

    #[test]
    fn the_player_has_folders_of_their_own() {
        let folders = Folders::of_the_player();
        assert!(folders.is_some_and(|f| f.reports().ends_with("rapports")));
    }

    #[test]
    fn preferences_that_cannot_be_read_are_not_missing() -> io::Result<()> {
        let temporary = Temporary::new("unreadable");
        let folders = Folders::under(&temporary.0);
        assert!(matches!(folders.read_preferences(), Read::Missing));
        fs::create_dir_all(&folders.preferences)?;
        assert!(matches!(folders.read_preferences(), Read::Unusable(_)));
        Ok(())
    }
}
