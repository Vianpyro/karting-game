//! The tracks of the players of this computer.

use std::fmt;
use std::fs;
use std::io;
use std::mem;
use std::path::PathBuf;

use authority::Road;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cardboard::Drawing;
use crate::chart::Chart;
use crate::files;

/// What a new track starts from.
pub const STARTER: &str = include_str!("../../../tracks/starter.toml");
const EXTENSION: &str = "toml";
/// Of a file, in bytes. A longer one could not be sent to a room.
const LARGEST: u64 = 32_768;
/// Of a name.
pub(crate) const LETTERS: usize = 32;

/// Where they are.
#[derive(Clone, Debug, Resource)]
pub struct Tracks(PathBuf);

/// What a player calls a track. It has letters, on one line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TrackName(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("the name of a track has 1 to {LETTERS} characters, on one line")]
pub struct TrackNameError;

/// A track on the disk, which may not be ready for a race.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub name: TrackName,
    /// The track file, without its name.
    pub source: String,
    file: PathBuf,
}

/// The first line of a file. A track file follows it.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Head {
    name: TrackName,
}

impl TryFrom<String> for TrackName {
    type Error = TrackNameError;

    fn try_from(name: String) -> Result<Self, TrackNameError> {
        let name = name.trim();
        if (1..=LETTERS).contains(&name.chars().count()) && !name.contains(char::is_control) {
            Ok(Self(name.into()))
        } else {
            Err(TrackNameError)
        }
    }
}

impl From<TrackName> for String {
    fn from(name: TrackName) -> Self {
        name.0
    }
}

impl fmt::Display for TrackName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TrackName {
    /// The same name when none of `others` has it, or else with the first free number.
    #[must_use]
    pub(crate) fn unlike(self, others: &[Kept]) -> Self {
        let is_free = |name: &Self| others.iter().all(|kept| kept.own.name != *name);
        if is_free(&self) {
            return self;
        }
        let numbered = |number: usize| {
            let end = format!(" {number}");
            let kept: String = self.0.chars().take(LETTERS - end.len()).collect();
            Self(format!("{}{end}", kept.trim_end()))
        };
        // One more than the tracks is always enough.
        let mut names = (2..=others.len() + 2).map(numbered);
        names.find(is_free).unwrap_or(self)
    }
}

/// A track of the shelf, and what was found in it.
#[derive(Debug)]
pub(crate) struct Kept {
    pub(crate) own: Own,
    pub(crate) reading: Reading,
}

/// Reading a track takes as long as a few frames, so another thread does it.
#[derive(Debug)]
pub(crate) enum Reading {
    Underway(Task<Option<(Road, Chart, Image)>>),
    Done {
        road: Road,
        chart: Chart,
        map: Handle<Image>,
    },
    /// It cannot be raced.
    Failed,
}

impl Reading {
    fn of(source: &str) -> Self {
        let source = source.to_owned();
        Self::Underway(
            AsyncComputeTaskPool::get_or_init(default).spawn(async move {
                let road = Road::read(&source)
                    .inspect_err(|e| info!("a track of the player is not ready: {e}"))
                    .ok()?;
                let chart = Chart::of(road.track());
                let map = chart.draw(road.track());
                Some((road, chart, map))
            }),
        )
    }

    pub(crate) fn drawing(&self) -> Option<Drawing<'_>> {
        match self {
            Self::Done { chart, map, .. } => Some(Drawing::Own(chart, map)),
            Self::Underway(_) | Self::Failed => None,
        }
    }

    fn is_over(&self) -> bool {
        matches!(self, Self::Underway(task) if task.is_finished())
    }

    fn finish(&mut self, images: &mut Assets<Image>) {
        *self = match mem::replace(self, Self::Failed) {
            Self::Underway(task) => match block_on(task) {
                Some((road, chart, map)) => Self::Done {
                    road,
                    chart,
                    map: images.add(map),
                },
                None => Self::Failed,
            },
            known => known,
        };
    }
}

/// The tracks of the disk, as the menu last saw them, and the one that new tracks start from.
#[derive(Debug, Resource)]
pub struct Shelf {
    tracks: Vec<Kept>,
    starter: Reading,
}

impl Default for Shelf {
    fn default() -> Self {
        Self {
            tracks: Vec::new(),
            starter: Reading::of(STARTER),
        }
    }
}

impl Shelf {
    pub(crate) fn tracks(&self) -> &[Kept] {
        &self.tracks
    }

    pub(crate) fn starter(&self) -> &Reading {
        &self.starter
    }

    /// The track file of this one, when it can be raced.
    pub(crate) fn raceable(&self, at: usize) -> Option<&str> {
        let kept = self.tracks.get(at)?;
        matches!(kept.reading, Reading::Done { .. }).then_some(&kept.own.source)
    }

    /// Looks at the disk again. What did not change is not read twice.
    pub(crate) fn fill(&mut self, from: &Tracks) -> io::Result<()> {
        let all = from.all()?;
        let mut before = mem::take(&mut self.tracks);
        let kept = all.into_iter().map(|own| {
            let same = |kept: &Kept| kept.own.source == own.source && kept.own.file == own.file;
            let reading = match before.iter().position(same) {
                Some(at) => before.swap_remove(at).reading,
                None => Reading::of(&own.source),
            };
            Kept { own, reading }
        });
        self.tracks = kept.collect();
        Ok(())
    }

    pub(crate) fn place_of(&self, own: &Own) -> usize {
        let mut tracks = self.tracks.iter();
        let place = tracks.position(|kept| kept.own.file == own.file);
        place.unwrap_or_default()
    }

    fn readings(&mut self) -> impl Iterator<Item = &mut Reading> {
        let tracks = self.tracks.iter_mut().map(|kept| &mut kept.reading);
        tracks.chain([&mut self.starter])
    }
}

/// Puts on the shelf what other threads have read.
pub(crate) fn settle(mut shelf: ResMut<Shelf>, mut images: ResMut<Assets<Image>>) {
    let is_over = |reading: &mut Reading| reading.is_over();
    if shelf.bypass_change_detection().readings().any(is_over) {
        let over = shelf.readings().filter(|reading| reading.is_over());
        over.for_each(|reading| reading.finish(&mut images));
    }
}

impl Tracks {
    /// None when the system does not say where the player's files go.
    pub fn of_the_player() -> Option<Self> {
        let folders = ProjectDirs::from("", "", "grand-petit-prix")?;
        Some(Self(folders.data_dir().join("tracks")))
    }

    /// In the order of their names. A file that cannot be read is left alone.
    pub fn all(&self) -> io::Result<Vec<Own>> {
        let folder = match fs::read_dir(&self.0) {
            Ok(folder) => folder,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut all = Vec::new();
        for file in folder {
            let file = file?.path();
            if file.extension().is_none_or(|end| end != EXTENSION) {
                continue;
            }
            match read(&file) {
                Ok((name, source)) => all.push(Own { name, source, file }),
                Err(e) => warn!("the track {} cannot be read: {e}", file.display()),
            }
        }
        all.sort_by_cached_key(|own| (own.name.0.to_lowercase(), own.file.clone()));
        Ok(all)
    }

    pub fn add(&self, name: TrackName, source: &str) -> io::Result<Own> {
        fs::create_dir_all(&self.0)?;
        // Another game may add one at the same time.
        let file = (1..=u32::MAX).find_map(|number| {
            let file = self.0.join(number.to_string()).with_extension(EXTENSION);
            match fs::File::create_new(&file) {
                Ok(_) => Some(Ok(file)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e)),
            }
        });
        let own = Own {
            name,
            source: source.into(),
            file: file.unwrap_or(Err(io::ErrorKind::AlreadyExists.into()))?,
        };
        own.write()?;
        Ok(own)
    }
}

impl Own {
    pub fn rename(&mut self, name: TrackName) -> io::Result<()> {
        let renamed = Self {
            name,
            ..self.clone()
        };
        renamed.write()?;
        *self = renamed;
        Ok(())
    }

    /// For good.
    pub fn delete(self) -> io::Result<()> {
        fs::remove_file(self.file)
    }

    fn write(&self) -> io::Result<()> {
        let name = self.name.clone();
        let head = toml::to_string(&Head { name }).map_err(io::Error::other)?;
        files::write(&self.file, format!("{head}{}", self.source).as_bytes())
    }
}

fn read(file: &PathBuf) -> io::Result<(TrackName, String)> {
    if fs::metadata(file)?.len() > LARGEST {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let text = fs::read_to_string(file)?;
    let (head, source) = text.split_once('\n').unwrap_or((&text, ""));
    let Head { name } = toml::from_str(head).map_err(io::Error::other)?;
    Ok((name, source.into()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    pub(crate) struct Folder(PathBuf);

    impl Folder {
        pub(crate) fn new(name: &str) -> (Self, Tracks) {
            let path = std::env::temp_dir().join(format!("karting-{name}-{}", std::process::id()));
            (Self(path.clone()), Tracks(path))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.0);
        }
    }

    fn name(name: &str) -> TrackName {
        name.to_owned().try_into().unwrap()
    }

    /// A shelf whose tracks are read, the last one not being a track. Names are as long as they can
    /// be.
    pub(crate) fn full(tracks: usize) -> Shelf {
        let mut images = Assets::<Image>::default();
        let kept = (1..=tracks)
            .map(|at| {
                let source = if at == tracks { "nothing" } else { STARTER };
                let long = [
                    "Le grand tour du salon renversant",
                    "Wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww",
                ];
                let long: String = long[at % 2].chars().take(LETTERS).collect();
                let own = Own {
                    name: name(&long),
                    source: source.into(),
                    file: at.to_string().into(),
                };
                let reading = Reading::of(source);
                Kept { own, reading }
            })
            .collect();
        let mut shelf = Shelf {
            tracks: kept,
            ..Shelf::default()
        };
        shelf
            .readings()
            .for_each(|reading| reading.finish(&mut images));
        shelf
    }

    fn names(tracks: &Tracks) -> Vec<String> {
        let all = tracks.all().unwrap();
        all.iter().map(|own| own.name.to_string()).collect()
    }

    #[test]
    fn a_name_is_short_and_on_one_line() {
        let named = |name: &str| TrackName::try_from(name.to_owned());
        assert_eq!(named("  L'été \"fou\" ").unwrap().0, "L'été \"fou\"");
        assert_eq!(named(&"é".repeat(32)).unwrap().0.chars().count(), 32);
        for refused in ["", "  ", "a\nb", "a\u{7}", &"a".repeat(33)] {
            assert_eq!(named(refused), Err(TrackNameError), "{refused:?}");
        }
    }

    #[test]
    fn a_track_is_kept_renamed_and_deleted() {
        let (_folder, tracks) = Folder::new("tracks");
        assert!(tracks.all().unwrap().is_empty());
        let mut own = tracks.add(name("L'été \"\\ fou\""), STARTER).unwrap();
        tracks.add(name("a loop"), "not a track yet").unwrap();
        fs::write(tracks.0.join("notes.txt"), "mine").unwrap();
        fs::write(tracks.0.join("torn.toml"), "name = 3\n").unwrap();
        let large = format!("name = \"large\"\n{}", " ".repeat(32_768));
        fs::write(tracks.0.join("large.toml"), large).unwrap();
        assert_eq!(names(&tracks), ["a loop", "L'été \"\\ fou\""]);
        assert_eq!(tracks.all().unwrap()[1], own);

        own.rename(name("Zut")).unwrap();
        let all = tracks.all().unwrap();
        assert_eq!(all[1], own);
        assert_eq!(
            (&*all[1].source, &*all[0].source),
            (STARTER, "not a track yet")
        );
        own.delete().unwrap();
        assert_eq!(names(&tracks), ["a loop"]);
        assert!(tracks.0.join("torn.toml").exists() && tracks.0.join("notes.txt").exists());
    }

    #[test]
    fn a_copy_gets_the_first_free_number() {
        let (_folder, tracks) = Folder::new("copies");
        let mut shelf = Shelf::default();
        let long = "x".repeat(32);
        for expected in ["House", "House 2", "House 3"] {
            shelf.fill(&tracks).unwrap();
            let free = name("House").unlike(shelf.tracks());
            assert_eq!(free.0, expected);
            tracks.add(free, STARTER).unwrap();
        }
        tracks.add(name(&long), STARTER).unwrap();
        shelf.fill(&tracks).unwrap();
        let free = name(&long).unlike(shelf.tracks());
        assert_eq!(free.0, format!("{} 2", "x".repeat(30)));
    }

    #[test]
    fn the_starter_is_a_closed_loop_in_a_room() {
        let road = Road::read(STARTER).unwrap();
        let track = road.track();
        assert!(track.closing().is_some() && track.interior().is_some());
        assert!(
            (400.0..900.0).contains(&track.length()),
            "{}",
            track.length()
        );
    }
}
