//! The races of the players of this computer, kept to be seen again.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, io};

use bevy::app::AppExit;
use bevy::prelude::*;
use directories::ProjectDirs;
use replay::{Label, Tape};

use crate::Screen;
use crate::choice::Offer;
use crate::files;
use crate::race::{Driving, End};

/// How many races stay by themselves. An older one leaves its place, unless a player keeps it.
const RECENT: usize = 20;
const EXTENSION: &str = "tape";
/// More than the longest label.
const HEAD: u64 = 4096;

/// Where they are. Without it, a race is forgotten when it is left.
#[derive(Clone, Debug, Resource)]
pub struct Races(PathBuf);

/// The folder of a race tells whether it stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stay {
    /// Until enough others come.
    Recent,
    Kept,
}

impl Stay {
    fn folder(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Kept => "kept",
        }
    }

    pub(crate) fn other(self) -> Self {
        match self {
            Self::Recent => Self::Kept,
            Self::Kept => Self::Recent,
        }
    }
}

/// A race on the disk.
#[derive(Clone, Debug, PartialEq)]
pub struct Souvenir {
    pub label: Label,
    pub stay: Stay,
    name: String,
}

/// The races of the disk, as they were when the menu opened.
#[derive(Debug, Default, Resource)]
pub struct Album(pub(crate) Vec<Souvenir>);

/// A race that is about to be seen again.
#[derive(Default, Resource)]
pub struct Projector(pub(crate) Option<Arc<Tape>>);

impl Races {
    /// None when the system does not say where the player's files go.
    pub fn of_the_player() -> Option<Self> {
        let folders = ProjectDirs::from("", "", "grand-petit-prix")?;
        Some(Self(folders.data_dir().join("races")))
    }

    /// The latest one first. A file that cannot be read is left alone.
    pub fn all(&self) -> Vec<Souvenir> {
        let all = [Stay::Recent, Stay::Kept].into_iter().flat_map(|stay| {
            let names = self.names(stay).unwrap_or_else(|e| {
                error!("the races cannot be listed: {e}");
                Vec::new()
            });
            names.into_iter().filter_map(move |name| {
                let mut head = Vec::new();
                let file = File::open(self.file(stay, &name));
                let read = file.and_then(|file| file.take(HEAD).read_to_end(&mut head));
                let label = read.map(|_| Label::decode(&head));
                match label {
                    Ok(Ok(label)) => Some(Souvenir { label, stay, name }),
                    Ok(Err(e)) => {
                        warn!("the race {name} cannot be read: {e}");
                        None
                    }
                    Err(e) => {
                        warn!("the race {name} cannot be read: {e}");
                        None
                    }
                }
            })
        });
        let mut all: Vec<_> = all.collect();
        all.sort_by_key(|race| std::cmp::Reverse(race.label.raced_at));
        all
    }

    pub fn read(&self, race: &Souvenir) -> io::Result<Tape> {
        let bytes = fs::read(self.file(race.stay, &race.name))?;
        let (tape, _) = Tape::decode(&bytes).map_err(io::Error::other)?;
        Ok(tape)
    }

    /// Keeps a race, or lets it go with the recent ones. Even the oldest stays until another race
    /// comes, so that a player can change their mind.
    pub fn put(&self, race: &mut Souvenir, stay: Stay) -> io::Result<()> {
        let to = self.file(stay, &race.name);
        if let Some(folder) = to.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::rename(self.file(race.stay, &race.name), to)?;
        race.stay = stay;
        Ok(())
    }

    fn add(&self, tape: &Tape, label: &Label) -> io::Result<()> {
        // Two games may finish a race in the same second.
        let name = format!("{:012}-{}", label.raced_at, std::process::id());
        files::write(&self.file(Stay::Recent, &name), &tape.encode(label))?;
        self.forget_the_oldest()
    }

    fn forget_the_oldest(&self) -> io::Result<()> {
        let mut names = self.names(Stay::Recent)?;
        names.sort_unstable();
        let extra = names.len().saturating_sub(RECENT);
        names[..extra]
            .iter()
            .try_for_each(|name| fs::remove_file(self.file(Stay::Recent, name)))
    }

    /// Only of races, whatever else a folder holds.
    fn names(&self, stay: Stay) -> io::Result<Vec<String>> {
        let folder = match fs::read_dir(self.0.join(stay.folder())) {
            Ok(folder) => folder,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut names = Vec::new();
        for file in folder {
            let path = file?.path();
            let is_a_race = path.extension().is_some_and(|end| end == EXTENSION);
            if let Some(name) = path.file_stem().and_then(|name| name.to_str())
                && is_a_race
            {
                names.push(name.to_owned());
            }
        }
        Ok(names)
    }

    fn file(&self, stay: Stay, name: &str) -> PathBuf {
        let folder: &Path = stay.folder().as_ref();
        self.0.join(folder).join(name).with_extension(EXTENSION)
    }
}

pub fn plugin(app: &mut App) {
    let can_add = resource_exists::<Races>.and_then(resource_exists::<Driving>);
    app.add_systems(
        OnExit(Screen::Race),
        add.before(End).run_if(can_add.clone()),
    )
    .add_systems(Last, add.run_if(can_add.and_then(on_message::<AppExit>)));
}

/// Once a player of this computer has finished it.
fn add(races: Res<Races>, driving: Res<Driving>, offer: Option<Res<Offer>>) {
    let Some(tape) = driving.tape() else { return };
    let race = driving.race();
    let mut here = race
        .karts()
        .filter(|(id, _)| tape.players().contains(&id.index()));
    if !here.any(|(_, kart)| kart.finished().is_some()) {
        return;
    }
    let raced_at = SystemTime::now().duration_since(UNIX_EPOCH);
    let raced_at = raced_at.map_or(0, |since| since.as_secs());
    let track = offer.and_then(|offer| {
        let mut tracks = offer.cups().flat_map(|cup| cup.tracks());
        let raced = tracks.find(|track| track.source == tape.source())?;
        Some(raced.id.to_string())
    });
    let label = tape.label(track.unwrap_or_default(), raced_at);
    if let Err(e) = races.add(tape, &label) {
        error!("the race cannot be kept: {e}");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use replay::Standing;
    use sim::{GridSize, Tuning};

    use super::*;
    use crate::choice::Steps;
    use crate::choice::tests::offer_of;
    use crate::race::tests::finished;

    pub(crate) struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> (Self, Races) {
            let path = std::env::temp_dir().join(format!("karting-{name}-{}", std::process::id()));
            (Self(path.clone()), Races(path))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.0);
        }
    }

    /// As many races, with the longest texts.
    pub(crate) fn album(races: u64) -> Album {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let one = |n: u64| Souvenir {
            label: Label {
                raced_at: now.as_secs() - 3_000 - 500 * 86_400 * (n % 2),
                track: ["t0", "Montagnes russes"][n as usize % 2].into(),
                standings: vec![Standing {
                    place: 10,
                    time: Some(754.32),
                }],
            },
            stay: [Stay::Recent, Stay::Kept][n as usize % 2],
            name: n.to_string(),
        };
        Album((0..races).map(one).collect())
    }

    fn tape() -> Tape {
        let house = include_str!("../../../tracks/house.toml");
        let grid = GridSize::new(2).unwrap();
        let setup =
            replay::Setup::new(house, grid, Tuning::default(), sim::Items::PutAway).unwrap();
        Tape::new(&setup, 0..1)
    }

    /// A folder with one race.
    pub(crate) fn stocked(name: &str) -> (Folder, Races) {
        let (folder, races) = Folder::new(name);
        let tape = tape();
        races.add(&tape, &tape.label("house".into(), 1)).unwrap();
        (folder, races)
    }

    fn times(races: &Races) -> Vec<(u64, Stay)> {
        let all = races.all();
        all.iter()
            .map(|race| (race.label.raced_at, race.stay))
            .collect()
    }

    #[test]
    fn the_oldest_race_leaves_unless_it_is_kept() {
        let (_folder, races) = Folder::new("races");
        assert!(races.all().is_empty());
        let tape = tape();
        let add = |at| races.add(&tape, &tape.label("house".into(), at)).unwrap();
        (1..=20).for_each(add);
        let mut first = races.all().pop().unwrap();
        assert_eq!(first.label.raced_at, 1);
        races.put(&mut first, Stay::Kept).unwrap();
        fs::write(races.0.join("recent/notes.txt"), "mine").unwrap();
        fs::write(races.0.join("recent/000000000000.tape"), "torn").unwrap();
        (21..=23).for_each(add);
        let now = times(&races);
        assert_eq!(now.len(), 21);
        assert_eq!((now[0], now[19]), ((23, Stay::Recent), (4, Stay::Recent)));
        assert_eq!(now[20], (1, Stay::Kept));
        assert_eq!(races.read(&first).unwrap().source(), tape.source());
        assert!(races.0.join("recent/notes.txt").exists());

        races.put(&mut first, Stay::Recent).unwrap();
        assert_eq!(times(&races).len(), 21, "until another race comes");
        add(24);
        let now = times(&races);
        assert_eq!((now.len(), now[19].0), (20, 5));
    }

    #[test]
    fn only_a_race_that_a_player_finished_is_added() {
        let (_folder, races) = Folder::new("added");
        for is_finished in [false, true] {
            let mut world = World::new();
            let offer = offer_of(1, Steps::OnlyChoices);
            let source = offer.cup().first().source.clone();
            world.insert_resource(races.clone());
            world.insert_resource(offer);
            world.insert_resource(finished(&source, is_finished));
            world.run_system_once(add).unwrap();
            let all = races.all();
            assert_eq!(all.len(), usize::from(is_finished));
            if let [race] = &all[..] {
                assert_eq!(race.label.track, "t0");
                assert!(race.label.raced_at > 1_700_000_000);
                assert!(race.label.standings[0].time.is_some());
            }
        }
    }
}
