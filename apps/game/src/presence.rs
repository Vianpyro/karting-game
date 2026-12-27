//! What Discord shows of the game on the profile of the player.

use std::ops::Range;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use discord_rich_presence::activity::{Activity, Assets, Timestamps};
use discord_rich_presence::error::Error;
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use serde_json::Value;
use sim::Race;

use crate::race::{Driving, Follow, lap_of};
use crate::settings::{DiscordStatus, Settings};
use crate::table::{Table, players};
use crate::texts::Language;

/// Of the public application that gives the name and the pictures.
const APPLICATION: &str = "1586493058403274882";
/// The name of the picture in that application.
const LOGO: &str = "logo";

const RHYTHM: Rhythm = Rhythm {
    // Discord accepts five changes in 20 seconds.
    rest: Duration::from_secs(4),
    retry: Duration::from_secs(15),
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Lobby,
    /// The players are all on this screen.
    Race {
        players: usize,
        course: Course,
    },
    /// The players are those of the whole room.
    OnlineRace {
        players: usize,
        course: Course,
    },
}

/// How far the best placed player of this screen is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Course {
    Countdown,
    Lap { lap: i32, rank: usize, karts: usize },
    Finished { rank: usize, karts: usize },
}

impl Doing {
    fn at(table: &Table, driving: &Driving) -> Option<Self> {
        let players = players(table.view()?);
        let course = Course::of(driving.race(), &driving.views())?;
        Some(if table.is_home() {
            Self::Race { players, course }
        } else {
            Self::OnlineRace { players, course }
        })
    }

    fn course(self) -> Option<Course> {
        match self {
            Self::Lobby => None,
            Self::Race { course, .. } | Self::OnlineRace { course, .. } => Some(course),
        }
    }
}

impl Course {
    /// None without a player.
    fn of(race: &Race, players: &Range<usize>) -> Option<Self> {
        let ranking = race.ranking();
        let place = ranking
            .iter()
            .position(|id| players.contains(&id.index()))?;
        let kart = race.kart(*ranking.get(place)?)?;
        let (rank, karts) = (place + 1, ranking.len());
        Some(if kart.finished().is_some() {
            Self::Finished { rank, karts }
        } else if race.clock() < 0.0 {
            Self::Countdown
        } else {
            let lap = lap_of(kart);
            Self::Lap { lap, rank, karts }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Status {
    doing: Doing,
    language: Language,
}

/// To the thread that talks to Discord. None takes the status away.
#[derive(Resource)]
struct Line(Sender<Option<Status>>);

struct Rhythm {
    /// Between two messages.
    rest: Duration,
    /// Before the same status is sent again, for a Discord opened since.
    retry: Duration,
}

pub fn plugin(app: &mut App) {
    let (line, wanted) = mpsc::channel();
    let discord = DiscordIpcClient::new(APPLICATION);
    // Discord may take its time to answer, which no frame should wait for.
    let thread = thread::Builder::new()
        .name("discord".into())
        .spawn(move || keep(discord, &wanted, &RHYTHM));
    match thread {
        Ok(_) => show_on(app, line),
        Err(e) => error!("Discord cannot be told about the game: {e}"),
    }
}

fn show_on(app: &mut App, line: Sender<Option<Status>>) {
    app.insert_resource(Line(line))
        .init_resource::<Settings>()
        .add_systems(Update, tell.after(Follow));
}

fn tell(
    line: Res<Line>,
    table: Option<Res<Table>>,
    driving: Option<Res<Driving>>,
    settings: Res<Settings>,
    mut told: Local<Option<Status>>,
) {
    let status = match settings.discord {
        DiscordStatus::Hidden => None,
        DiscordStatus::Shown => Some(Status {
            doing: table
                .zip(driving)
                .and_then(|(table, driving)| Doing::at(&table, &driving))
                .unwrap_or(Doing::Lobby),
            language: settings.language(),
        }),
    };
    if *told != status {
        *told = status;
        if line.0.send(status).is_err() {
            debug!("nothing talks to Discord any more");
        }
    }
}

/// Keeps Discord up to date until the game ends. Nothing is opened before a status is wanted.
fn keep(mut discord: impl DiscordIpc, wanted: &Receiver<Option<Status>>, rhythm: &Rhythm) {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64);
    let mut status = None;
    let mut open = false;
    loop {
        let news = match status {
            None => wanted.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(_) => wanted.recv_timeout(rhythm.retry),
        };
        match news {
            Ok(first) => status = wanted.try_iter().last().unwrap_or(first),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        open = match status {
            Some(status) => match show(&mut discord, open, status, since) {
                Ok(()) => true,
                Err(e) => {
                    debug!("Discord does not show the game: {e}");
                    false
                }
            },
            None => {
                if open && let Err(e) = discord.close() {
                    debug!("Discord was already gone: {e}");
                }
                false
            }
        };
        thread::sleep(rhythm.rest);
    }
}

fn show(
    discord: &mut impl DiscordIpc,
    open: bool,
    status: Status,
    since: i64,
) -> Result<(), Error> {
    if !open {
        discord.connect()?;
    }
    let texts = status.language.texts();
    let mut activity = Activity::new()
        .details((texts.presence)(status.doing))
        .timestamps(Timestamps::new().start(since))
        .assets(Assets::new().large_image(LOGO));
    if let Some(course) = status.doing.course() {
        activity = activity.state((texts.course)(course));
    }
    discord.set_activity(activity)?;
    // Unread answers would pile up until Discord blocks.
    let (_, answer) = discord.recv()?;
    if let Some(reason) = refusal(&answer) {
        debug!("Discord refuses the status: {reason}");
    }
    Ok(())
}

fn refusal(answer: &Value) -> Option<&Value> {
    (answer["evt"] == "ERROR").then(|| &answer["data"])
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::json;
    use sim::{GridSize, Tuning};
    use track::Track;

    use super::*;
    use crate::settings::Row;

    const LOBBY: Status = Status {
        doing: Doing::Lobby,
        language: Language::English,
    };

    const QUICK: Rhythm = Rhythm {
        rest: Duration::from_millis(1),
        retry: Duration::from_millis(20),
    };

    #[derive(Debug, PartialEq)]
    enum Heard {
        Opened,
        Shown(String),
        Closed,
    }

    /// Fails as often as `absent` says before it opens, and once after `leaves` messages.
    #[derive(Default)]
    struct Discord {
        heard: Arc<Mutex<Vec<Heard>>>,
        absent: usize,
        leaves: Option<usize>,
        answer: Vec<u8>,
    }

    impl DiscordIpc for Discord {
        fn get_client_id(&self) -> &str {
            APPLICATION
        }

        fn connect_ipc(&mut self) -> Result<(), Error> {
            if self.absent > 0 {
                self.absent -= 1;
                return Err(Error::IPCNotFound);
            }
            self.heard.lock().unwrap().push(Heard::Opened);
            Ok(())
        }

        fn write(&mut self, data: &[u8]) -> Result<(), Error> {
            let Ok(message) = serde_json::from_slice::<Value>(data) else {
                return Ok(());
            };
            if message["cmd"] == "SET_ACTIVITY" {
                if self.leaves == Some(0) {
                    self.leaves = None;
                    return Err(Error::NotConnected);
                }
                self.leaves = self.leaves.map(|left| left - 1);
                let activity = &message["args"]["activity"];
                assert!(activity["timestamps"]["start"].as_i64() > Some(1_700_000_000));
                assert_eq!(activity["assets"]["large_image"], LOGO);
                let lines = ["details", "state"].map(|line| activity[line].as_str());
                let lines: Vec<_> = lines.into_iter().flatten().collect();
                self.heard
                    .lock()
                    .unwrap()
                    .push(Heard::Shown(lines.join(" | ")));
            }
            self.answer = [&[1, 0, 0, 0, 2, 0, 0, 0], b"{}".as_slice()].concat();
            Ok(())
        }

        fn read(&mut self, buffer: &mut [u8]) -> Result<(), Error> {
            assert!(self.answer.len() >= buffer.len(), "Discord said nothing");
            let rest = self.answer.split_off(buffer.len());
            buffer.copy_from_slice(&self.answer);
            self.answer = rest;
            Ok(())
        }

        fn close(&mut self) -> Result<(), Error> {
            self.heard.lock().unwrap().push(Heard::Closed);
            Ok(())
        }
    }

    /// What Discord hears until `count` things were, each status being sent once the last is heard.
    fn hear(
        discord: Discord,
        rhythm: Rhythm,
        statuses: &[Option<Status>],
        count: usize,
    ) -> Vec<Heard> {
        let heard = discord.heard.clone();
        let (line, wanted) = mpsc::channel();
        let thread = thread::spawn(move || keep(discord, &wanted, &rhythm));
        let wait = |count| {
            for _ in 0..1000 {
                if heard.lock().unwrap().len() >= count {
                    return;
                }
                thread::sleep(Duration::from_millis(5));
            }
        };
        for status in statuses {
            let before = heard.lock().unwrap().len();
            line.send(*status).unwrap();
            wait(before + 1);
        }
        wait(count);
        drop(line);
        thread.join().unwrap();
        let mut heard = heard.lock().unwrap();
        heard.truncate(count);
        heard.drain(..).collect()
    }

    fn shown(text: &str) -> Heard {
        Heard::Shown(text.into())
    }

    #[test]
    fn a_status_is_shown_until_it_is_taken_away() {
        let heard = hear(Discord::default(), QUICK, &[Some(LOBBY)], 3);
        let lobby = || shown("In the lobby");
        assert_eq!(heard, [Heard::Opened, lobby(), lobby()]);

        let (line, wanted) = mpsc::channel();
        let discord = Discord::default();
        let heard = discord.heard.clone();
        // Only the last of those that wait is shown.
        for status in [None, Some(LOBBY), None] {
            line.send(status).unwrap();
        }
        drop(line);
        keep(discord, &wanted, &QUICK);
        assert_eq!(*heard.lock().unwrap(), [], "nothing was ever opened");
    }

    #[test]
    fn hiding_the_status_closes_the_connection() {
        let patient = Rhythm {
            retry: Duration::from_secs(60),
            ..QUICK
        };
        let heard = hear(Discord::default(), patient, &[Some(LOBBY), None], 3);
        let lobby = shown("In the lobby");
        assert_eq!(heard, [Heard::Opened, lobby, Heard::Closed]);
    }

    #[test]
    fn a_discord_opened_later_or_again_shows_the_game() {
        let late = Discord {
            absent: 3,
            leaves: Some(1),
            ..default()
        };
        let heard = hear(late, QUICK, &[Some(LOBBY)], 4);
        let lobby = || shown("In the lobby");
        assert_eq!(heard, [Heard::Opened, lobby(), Heard::Opened, lobby()]);
    }

    #[test]
    fn the_game_has_a_line_to_discord() {
        let mut app = App::new();
        // Without an update, nothing reaches the Discord of this computer.
        plugin(&mut app);
        assert!(app.world().contains_resource::<Line>());
    }

    #[test]
    fn a_refusal_has_a_reason() {
        let refused = json!({"evt": "ERROR", "data": {"code": 4000}});
        assert_eq!(refusal(&refused), Some(&json!({"code": 4000})));
        assert_eq!(refusal(&json!({"evt": null, "data": {}})), None);
    }

    #[test]
    fn a_race_has_a_second_line() {
        let course = Course::Lap {
            lap: 2,
            rank: 3,
            karts: 10,
        };
        let race = Status {
            doing: Doing::Race { players: 1, course },
            ..LOBBY
        };
        let heard = hear(Discord::default(), QUICK, &[Some(race)], 2);
        let lines = "Racing · 1 player on this screen | Lap 2/3 · 3rd of 10";
        assert_eq!(heard, [Heard::Opened, shown(lines)]);
    }

    #[test]
    fn the_best_placed_player_is_followed_to_the_finish() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let grid = GridSize::new(3).unwrap();
        let mut race = Race::new(Arc::new(track), grid, Tuning::default());
        assert_eq!(Course::of(&race, &(1..3)), Some(Course::Countdown));
        assert_eq!(Course::of(&race, &(0..0)), None);
        let mut laps = Vec::new();
        while race.karts().any(|(_, kart)| kart.finished().is_none()) {
            let inputs = bots::complete(&race, &[]);
            race.step(|id| inputs[id.index()]);
            assert!(race.clock() < 300.0);
            let of = |players| Course::of(&race, &players).unwrap();
            let (one, two, both) = (of(1..2), of(2..3), of(1..3));
            assert!(both == one || both == two);
            if let Course::Lap { lap, rank, karts } = both {
                assert!((1..=2).contains(&rank) && karts == 3, "{both:?}");
                if laps.last() != Some(&lap) {
                    laps.push(lap);
                }
            }
        }
        assert_eq!(laps, [1, 2, 3]);
        let mut ranks: Vec<_> = (0..3)
            .map(|kart| match Course::of(&race, &(kart..kart + 1)) {
                Some(Course::Finished { rank, karts: 3 }) => rank,
                other => panic!("{other:?}"),
            })
            .collect();
        ranks.sort();
        assert_eq!(ranks, [1, 2, 3]);
    }

    #[test]
    fn the_status_follows_the_game_and_the_settings() {
        let (line, wanted) = mpsc::channel();
        let mut app = App::new();
        app.insert_resource(Table::new().unwrap())
            .insert_resource(Settings::in_language(Language::English));
        show_on(&mut app, line);
        let mut next = |change: fn(&mut World)| {
            change(app.world_mut());
            app.update();
            app.update();
            wanted.try_iter().collect::<Vec<_>>()
        };
        assert_eq!(next(|_| {}), [Some(LOBBY)]);
        assert_eq!(next(|_| {}), []);
        let racing = next(|world| {
            let mut table = world.resource_mut::<Table>();
            table.bring(2);
            table.start();
            table.refresh();
            let driving = Driving::live(table.race().unwrap(), false).unwrap();
            world.insert_resource(driving);
        });
        let race = Status {
            doing: Doing::Race {
                players: 2,
                course: Course::Countdown,
            },
            ..LOBBY
        };
        assert_eq!(racing, [Some(race)]);
        let turn = |world: &mut World| {
            world.resource_mut::<Settings>().turn(Row::Discord, 1, &[]);
        };
        assert_eq!(next(turn), [None]);
        assert_eq!(next(turn), [Some(race)]);
    }
}
