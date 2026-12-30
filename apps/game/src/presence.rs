//! What Discord shows of the game on the profile of the player, and the friends it brings.

use std::hash::{BuildHasher, RandomState};
use std::ops::Range;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bevy::platform::cell::SyncCell;
use bevy::prelude::*;
use discord_rich_presence::activity::{Activity, Assets, Party, Secrets, Timestamps};
use discord_rich_presence::error::Error;
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use protocol::invitation::{RoomCode, RoomRequest};
use serde_json::{Value, json};
use sim::Race;
use track::GRID_PLACES;

use crate::lobby::Front;
use crate::race::{Driving, Follow, lap_of};
use crate::settings::{DiscordStatus, Settings};
use crate::table::{Server, Standing, Table, players};
use crate::texts::Language;
use crate::versions::DOWNLOAD;

/// Of the public application that gives the name and the pictures.
pub(crate) const APPLICATION: &str = "1586493058403274882";
/// The name of the picture in that application.
const LOGO: &str = "logo";
/// Said by Discord when the player accepts an invitation.
const JOIN: &str = "ACTIVITY_JOIN";

/// Between two messages. Discord accepts five changes in 20 seconds.
const REST: Duration = Duration::from_secs(4);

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
        if driving.playback().is_some() {
            return None;
        }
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

/// Lets the player invite friends to the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Invitation {
    code: RoomCode,
    players: usize,
    /// Anyone can read it on the profile, so the code cannot be found from it.
    party: u64,
}

impl Invitation {
    /// None without a room of the server, or without a place in it.
    fn to(table: &Table, secret: &RandomState) -> Option<Self> {
        let Standing::In(code) = table.standing() else {
            return None;
        };
        let players = players(table.view()?);
        (players < GRID_PLACES).then(|| Self {
            code,
            players,
            party: secret.hash_one(code),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Status {
    doing: Doing,
    invitation: Option<Invitation>,
    language: Language,
}

/// To the thread that talks to Discord. None takes the status away.
#[derive(Resource)]
struct Line(Sender<Option<Status>>);

/// The rooms the player accepts to go to, from the same thread.
#[derive(Resource)]
struct Joins(SyncCell<Receiver<RoomCode>>);

pub fn plugin(app: &mut App) {
    let (line, wanted) = mpsc::channel();
    let (door, joins) = mpsc::channel();
    let discord = DiscordIpcClient::new(APPLICATION);
    // Discord may take its time to answer, which no frame should wait for.
    let thread = thread::Builder::new()
        .name("discord".into())
        .spawn(move || {
            // Discord would start a build of a developer instead of the game that is installed.
            #[cfg(not(target_os = "macos"))]
            if crate::SERVER.is_some()
                && let Err(e) = crate::launch::register(APPLICATION)
            {
                warn!("Discord cannot start the game: {e}");
            }
            keep(discord, &wanted, &door, REST);
        });
    match thread {
        Ok(_) => show_on(app, line, joins),
        Err(e) => error!("Discord cannot be told about the game: {e}"),
    }
}

fn show_on(app: &mut App, line: Sender<Option<Status>>, joins: Receiver<RoomCode>) {
    app.insert_resource(Line(line))
        .insert_resource(Joins(SyncCell::new(joins)))
        .init_resource::<Settings>()
        .init_resource::<Front>()
        .add_systems(
            Update,
            (
                join.before(Follow).run_if(resource_exists::<Table>),
                tell.after(Follow),
            ),
        );
}

/// Goes to the room of a friend, even from a race.
fn join(
    mut joins: ResMut<Joins>,
    server: Option<Res<Server>>,
    mut table: ResMut<Table>,
    mut front: ResMut<Front>,
) {
    let Some(code) = joins.0.get().try_iter().last() else {
        return;
    };
    let Some(server) = server else {
        warn!("an invitation needs a server");
        return;
    };
    if table.standing() == Standing::In(code) {
        return;
    }
    *front = Front::default();
    if let Err(e) = table.go(&server, RoomRequest::Join { code }) {
        error!("the server cannot be used: {e}");
    }
}

fn tell(
    line: Res<Line>,
    table: Option<Res<Table>>,
    driving: Option<Res<Driving>>,
    settings: Res<Settings>,
    secret: Local<RandomState>,
    mut told: Local<Option<Status>>,
) {
    let status = match settings.discord {
        DiscordStatus::Hidden => None,
        DiscordStatus::Shown => Some(Status {
            invitation: table
                .as_ref()
                .and_then(|table| Invitation::to(table, &secret)),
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
fn keep(
    mut discord: impl DiscordIpc,
    wanted: &Receiver<Option<Status>>,
    door: &Sender<RoomCode>,
    rest: Duration,
) {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64);
    let mut status = None;
    let mut open = false;
    loop {
        let news = match status {
            None => wanted.recv().map_err(|_| TryRecvError::Disconnected),
            // The same status again finds a Discord opened since, and what it said meanwhile.
            Some(_) => wanted.try_recv(),
        };
        match news {
            Ok(first) => status = wanted.try_iter().last().unwrap_or(first),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return,
        }
        open = match status {
            Some(status) => match show(&mut discord, open, status, since, door) {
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
        thread::sleep(rest);
    }
}

fn show(
    discord: &mut impl DiscordIpc,
    open: bool,
    status: Status,
    since: i64,
    door: &Sender<RoomCode>,
) -> Result<(), Error> {
    if !open {
        discord.connect()?;
        let subscription = json!({"cmd": "SUBSCRIBE", "evt": JOIN, "args": {}, "nonce": JOIN});
        discord.send(subscription, 1)?;
    }
    let texts = status.language.texts();
    let mut activity = Activity::new()
        .details((texts.presence)(status.doing))
        // For a friend without the game. A button is refused beside an invitation, but not a link.
        .details_url(DOWNLOAD)
        .timestamps(Timestamps::new().start(since))
        .assets(Assets::new().large_image(LOGO).large_url(DOWNLOAD));
    if let Some(course) = status.doing.course() {
        activity = activity.state((texts.course)(course));
    }
    if let Some(Invitation {
        code,
        players,
        party,
    }) = status.invitation
    {
        let size = [players.max(1), GRID_PLACES].map(|count| count as i32);
        activity = activity
            .party(Party::new().id(format!("{party:016x}")).size(size))
            .secrets(Secrets::new().join(code.to_string()));
    }
    discord.set_activity(activity)?;
    // Never waits for more than the answer: on Windows, nothing can be written meanwhile.
    loop {
        let (_, message) = discord.recv()?;
        if message["evt"] == JOIN {
            match message["data"]["secret"].as_str().map(str::parse) {
                Some(Ok(code)) if door.send(code).is_ok() => {}
                _ => debug!("an invitation leads nowhere"),
            }
        }
        if let Some(reason) = refusal(&message) {
            debug!("Discord refuses a message: {reason}");
        }
        if message["cmd"] == "SET_ACTIVITY" {
            return Ok(());
        }
    }
}

fn refusal(answer: &Value) -> Option<&Value> {
    (answer["evt"] == "ERROR").then(|| &answer["data"])
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use std::sync::{Arc, Mutex};

    use net::testing::start_server;
    use sim::{GridSize, Tuning};
    use track::Track;

    use super::*;
    use crate::choice::Steps;
    use crate::choice::tests::offer_of;
    use crate::lobby::Draft;
    use crate::settings::Row;
    use crate::table::Chance;

    const LOBBY: Status = Status {
        doing: Doing::Lobby,
        invitation: None,
        language: Language::English,
    };

    const QUICK: Duration = Duration::from_millis(1);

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
        /// The secrets of the invitations accepted before the first status.
        accepted: Vec<&'static str>,
        activities: Arc<Mutex<Vec<Value>>>,
        answer: Vec<u8>,
    }

    impl Discord {
        fn say(&mut self, message: &Value) {
            let text = message.to_string();
            self.answer.extend(1_u32.to_le_bytes());
            self.answer.extend((text.len() as u32).to_le_bytes());
            self.answer.extend(text.bytes());
        }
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
            self.answer.clear();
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
                assert_eq!(activity["assets"]["large_url"], DOWNLOAD);
                assert_eq!(activity["details_url"], DOWNLOAD);
                self.activities.lock().unwrap().push(activity.clone());
                let lines = ["details", "state"].map(|line| activity[line].as_str());
                let lines: Vec<_> = lines.into_iter().flatten().collect();
                self.heard
                    .lock()
                    .unwrap()
                    .push(Heard::Shown(lines.join(" | ")));
            }
            if message["cmd"] == "SUBSCRIBE" {
                assert_eq!(message["evt"], JOIN);
                for secret in std::mem::take(&mut self.accepted) {
                    let data = json!({"secret": secret});
                    self.say(&json!({"cmd": "DISPATCH", "evt": JOIN, "data": data}));
                }
            }
            self.say(&json!({"cmd": message["cmd"], "evt": null}));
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
    fn hear(discord: Discord, statuses: &[Option<Status>], count: usize) -> Vec<Heard> {
        let heard = discord.heard.clone();
        let (line, wanted) = mpsc::channel();
        let (door, _joins) = mpsc::channel();
        let thread = thread::spawn(move || keep(discord, &wanted, &door, QUICK));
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
        let heard = hear(Discord::default(), &[Some(LOBBY)], 3);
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
        keep(discord, &wanted, &mpsc::channel().0, QUICK);
        assert_eq!(*heard.lock().unwrap(), [], "nothing was ever opened");
    }

    #[test]
    fn hiding_the_status_closes_the_connection() {
        let discord = Discord::default();
        let heard = discord.heard.clone();
        let (line, wanted) = mpsc::channel();
        line.send(Some(LOBBY)).unwrap();
        let thread = thread::spawn(move || keep(discord, &wanted, &mpsc::channel().0, QUICK));
        while heard.lock().unwrap().len() < 2 {
            thread::yield_now();
        }
        line.send(None).unwrap();
        drop(line);
        thread.join().unwrap();
        let heard = heard.lock().unwrap();
        assert_eq!(heard.last(), Some(&Heard::Closed));
        let closed = heard.iter().filter(|heard| **heard == Heard::Closed);
        assert_eq!(closed.count(), 1);
    }

    #[test]
    fn a_discord_opened_later_or_again_shows_the_game() {
        let late = Discord {
            absent: 3,
            leaves: Some(1),
            ..default()
        };
        let heard = hear(late, &[Some(LOBBY)], 4);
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
        let heard = hear(Discord::default(), &[Some(race)], 2);
        let lines = "Racing · 1 player on this screen | Lap 2/3 · 3rd of 10";
        assert_eq!(heard, [Heard::Opened, shown(lines)]);
    }

    #[test]
    fn the_best_placed_player_is_followed_to_the_finish() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let grid = GridSize::new(3).unwrap();
        let mut race = Race::new(
            Arc::new(track),
            grid,
            Tuning::default(),
            sim::Items::PutAway,
        );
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
    fn a_room_is_joined_with_a_secret() {
        let code: RoomCode = "K7QP-2M9X".parse().unwrap();
        let invitation = Invitation {
            code,
            players: 0,
            party: 255,
        };
        let mut discord = Discord {
            accepted: vec!["nope", "K7QP-2M9X"],
            ..default()
        };
        let (door, joins) = mpsc::channel();
        let mut show = |open, invitation| {
            let status = Status {
                invitation,
                ..LOBBY
            };
            show(&mut discord, open, status, 1_800_000_000, &door).unwrap();
            assert!(discord.answer.is_empty());
        };
        show(false, Some(invitation));
        show(true, None);
        assert_eq!(joins.try_iter().collect::<Vec<_>>(), [code]);
        let activities = discord.activities.lock().unwrap();
        let party = json!({"id": "00000000000000ff", "size": [1, 10]});
        assert_eq!(activities[0]["party"], party);
        assert_eq!(activities[0]["secrets"], json!({"join": "K7QP-2M9X"}));
        assert_eq!(activities[1].get("party"), None);
        assert_eq!(activities[1].get("secrets"), None);
    }

    #[tokio::test]
    async fn a_friend_arrives_in_the_room() {
        let server = Server(start_server().await);
        let [mut host, mut friend] = [(); 2].map(|()| {
            let (line, wanted) = mpsc::channel();
            let (door, joins) = mpsc::channel();
            let mut app = App::new();
            app.insert_resource(Table::new(&offer_of(1, Steps::OnlyChoices), Chance(1)).unwrap())
                .insert_resource(server.clone());
            show_on(&mut app, line, joins);
            app.add_systems(
                Update,
                (|mut table: ResMut<Table>| table.refresh()).in_set(Follow),
            );
            (app, wanted, door)
        });
        let invitation = async |(app, wanted, _): &mut (App, Receiver<_>, _), players| {
            for _ in 0..500 {
                app.update();
                let last: Option<Option<Status>> = wanted.try_iter().last();
                let invitation = last.flatten().and_then(|status| status.invitation);
                if let Some(found) = invitation.filter(|found| found.players == players) {
                    return found;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("no invitation");
        };
        host.0
            .world_mut()
            .resource_mut::<Table>()
            .go(&server, RoomRequest::Create)
            .unwrap();
        host.0
            .world_mut()
            .resource_mut::<Table>()
            .bring(vec![sim::Player::default(); 1]);
        let first = invitation(&mut host, 1).await;

        *friend.0.world_mut().resource_mut() = Front::Code(Draft::default());
        friend.2.send(first.code).unwrap();
        friend.0.update();
        assert_eq!(*friend.0.world().resource::<Front>(), Front::default());
        friend
            .0
            .world_mut()
            .resource_mut::<Table>()
            .bring(vec![sim::Player::default(); 2]);
        let same = invitation(&mut friend, 3).await;
        assert_eq!(same.code, first.code);
        assert_ne!(same.party, first.party, "each computer has its own secret");

        friend.2.send(first.code).unwrap();
        friend.0.update();
        let standing = friend.0.world().resource::<Table>().standing();
        assert_eq!(standing, Standing::In(first.code), "it stays there");

        friend
            .0
            .world_mut()
            .resource_mut::<Table>()
            .bring(vec![sim::Player::default(); 9]);
        for _ in 0..500 {
            friend.0.update();
            let table = friend.0.world().resource::<Table>();
            if table
                .view()
                .is_some_and(|view| players(view) == GRID_PLACES)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let last = friend.1.try_iter().last().unwrap().unwrap();
        assert_eq!(last.invitation, None, "the room is full");
    }

    #[test]
    fn the_status_follows_the_game_and_the_settings() {
        let (line, wanted) = mpsc::channel();
        let mut app = App::new();
        app.insert_resource(Table::new(&offer_of(1, Steps::OnlyChoices), Chance(1)).unwrap())
            .insert_resource(Settings::in_language(Language::English));
        show_on(&mut app, line, mpsc::channel().1);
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
            table.govern(sim::Governance::Host);
            table.bring(vec![sim::Player::default(); 2]);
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
