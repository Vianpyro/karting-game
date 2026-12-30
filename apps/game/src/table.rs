//! Where this station plays: a room of its own, or one of the server. The rules are the same.

use std::error::Error;
use std::hash::{BuildHasher, RandomState};
use std::ops::Range;

use authority::{Courses, Lots, Road, Room, StationId};
use bevy::prelude::*;
use input::DriveInput;
use net::station::StationError;
use net::station::online::{Link, Online, Traffic};
use prediction::{Prediction, Progress};
use protocol::invitation::{EntryRefusal, RoomCode, RoomRequest};
use protocol::pairing::StationKey;
use protocol::race::RaceId;
use protocol::room::{RaceView, RoomView, StageView, StationMessage, Wait};
use replay::Setup;
use sim::{Governance, GridSize, Items, Player, Tuning};
use track::{CupId, GRID_PLACES, TrackError};

use crate::choice::Offer;

/// Nobody else enters the room of a station.
const KEY: StationKey = StationKey::new([0; 16]);

/// The address of the server, when there is one.
#[derive(Clone, Debug, Resource)]
pub struct Server(pub String);

/// Where the draws of the races at home start. Only tests choose it.
#[derive(Clone, Copy, Debug, Resource)]
pub struct Chance(pub u64);

impl Default for Chance {
    fn default() -> Self {
        Self(RandomState::new().hash_one(()))
    }
}

#[derive(Resource)]
pub struct Table {
    home: Home,
    away: Option<Online>,
    /// The last one known, even while the connection is being repaired.
    view: Option<RoomView>,
    /// A race this station went out of, which the server may still announce.
    left: Option<RaceId>,
    courses: Courses,
    /// The last one of the players that was raced.
    own: Option<Road>,
}

struct Home {
    room: Room,
    station: StationId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Home,
    Connecting,
    In(RoomCode),
    Refused(EntryRefusal),
}

impl Table {
    pub fn new(offer: &Offer, chance: Chance) -> Result<Self, Box<dyn Error>> {
        let courses = Courses::of(offer.catalog())?;
        let mut home = Home::with(&courses, chance)?;
        home.tell(StationMessage::Cup(offer.cup().id.clone()));
        Ok(Self {
            view: home.room.view(home.station),
            home,
            away: None,
            left: None,
            courses,
            own: None,
        })
    }

    /// Races on this cup from the next race on, wherever this station decides without a vote.
    pub(crate) fn choose(&mut self, cup: &CupId) {
        self.home.tell(StationMessage::Cup(cup.clone()));
        if let Some(online) = &self.away {
            online.race_on(cup.clone());
        }
        self.refresh();
    }

    /// The cup of the next race.
    pub(crate) fn cup(&self) -> &CupId {
        let known = self.view.as_ref().map(|view| &view.cup);
        known.unwrap_or(self.home.room.next().cup())
    }

    /// Goes to a room of the server.
    pub fn go(&mut self, server: &Server, entry: RoomRequest) -> Result<(), StationError> {
        self.away = Some(Online::open(&server.0, entry)?);
        self.view = None;
        self.left = None;
        Ok(())
    }

    pub fn go_home(&mut self) {
        self.away = None;
        self.left = None;
        self.home.tell(StationMessage::Leave);
        self.refresh();
    }

    pub fn standing(&self) -> Standing {
        match self.away.as_ref().map(Online::link) {
            None => Standing::Home,
            Some(Link::Connecting) => Standing::Connecting,
            Some(Link::Open { code, .. }) => Standing::In(code),
            Some(Link::Refused(reason)) => Standing::Refused(reason),
        }
    }

    /// None without a connection to the server.
    pub(crate) fn traffic(&self) -> Option<Traffic> {
        self.away.as_ref()?.traffic()
    }

    pub fn is_home(&self) -> bool {
        self.away.is_none()
    }

    pub fn view(&self) -> Option<&RoomView> {
        self.view.as_ref()
    }

    pub fn is_host(&self) -> bool {
        self.view.as_ref().is_some_and(|view| view.you == view.host)
    }

    /// Whether this station chooses the next race without a vote: its host decides, or nobody else
    /// plays in the room.
    pub(crate) fn decides(&self) -> bool {
        let view = self.view.as_ref();
        view.is_some_and(|view| self.decides_with(view.crews().nth(view.you.into()).unwrap_or(0)))
    }

    /// The same with this many players here, before the room knows them.
    pub(crate) fn decides_with(&self, here: usize) -> bool {
        let Some(view) = &self.view else {
            return false;
        };
        let others = players(view) - view.crews().nth(view.you.into()).unwrap_or(0);
        match view.governance {
            Governance::Host => self.is_host(),
            Governance::Together => others == 0 && here <= 1,
        }
    }

    /// Whether another station chooses for this one.
    pub(crate) fn is_led(&self) -> bool {
        let view = self.view.as_ref();
        view.is_some_and(|view| view.governance == Governance::Host) && !self.is_host()
    }

    /// Whether the cup of the next race is already known to everyone.
    pub(crate) fn is_settled(&self) -> bool {
        self.is_led() || self.is_home() && self.decides() || self.is_drawn()
    }

    pub(crate) fn is_drawn(&self) -> bool {
        let view = self.view.as_ref();
        view.is_some_and(|view| matches!(view.wait, Wait::Drawing { .. }))
    }

    /// Chooses whether the next races have items, at home and in the room of which this station is
    /// the host.
    pub fn deal(&mut self, items: Items) {
        self.home.tell(StationMessage::Items(items));
        if let Some(online) = &self.away {
            online.deal(items);
        }
    }

    /// The same, about who decides.
    pub fn govern(&mut self, governance: Governance) {
        self.home.tell(StationMessage::Govern(governance));
        if let Some(online) = &self.away {
            online.govern(governance);
        }
        self.refresh();
    }

    /// The race this station takes part in.
    pub fn race(&self) -> Option<&RaceView> {
        match &self.view.as_ref()?.stage {
            StageView::Race(race) if race.karts > 0 && self.left != Some(race.id) => Some(race),
            _ => None,
        }
    }

    /// The track file of the race, or of the next one.
    pub fn track(&self) -> &str {
        if let Some(race) = self.race() {
            return &race.track;
        }
        let next = self.courses.find(self.cup());
        next.unwrap_or(self.home.room.next()).road().source()
    }

    /// What a race of the room starts from. Its track is only read again when this game does not have
    /// it, as reading one can take as long as a frame.
    pub(crate) fn setup(&self, race: &RaceView) -> Result<Setup, TrackError> {
        let (source, grid, tuning) = (&race.track, race.grid.clone(), Tuning::default());
        let own = self.own.as_ref().filter(|road| road.source() == source);
        match self.courses.read_from(source).or(own) {
            Some(road) => {
                let track = road.track().clone();
                Ok(Setup::on(track, source, grid, tuning, race.items))
            }
            None => Setup::new(source, grid, tuning, race.items),
        }
    }

    /// The places of the local players in the race, or in the next one.
    pub fn places(&self) -> Range<usize> {
        if let Some(race) = self.race() {
            let first = usize::from(race.first);
            return first..first + usize::from(race.karts);
        }
        let Some(view) = &self.view else {
            return 0..GRID_PLACES;
        };
        let you = usize::from(view.you);
        let first: usize = view.crews().take(you).sum();
        let others = players(view) - view.crews().nth(you).unwrap_or(0);
        first..first + GRID_PLACES.saturating_sub(others)
    }

    /// Who plays on this station, from the next race on.
    pub fn bring(&mut self, players: Vec<Player>) {
        match &self.away {
            Some(online) => online.bring(players),
            None => self.home.tell(StationMessage::Players(players)),
        }
    }

    /// Adds karts to the next race, or removes some. Without effect when another station decides.
    pub fn resize(&mut self, more: isize) {
        let Some(view) = self.view.as_ref().filter(|_| !self.is_led()) else {
            return;
        };
        let karts = view.grid.get().saturating_add_signed(more);
        let Some(grid) = GridSize::new(karts.max(players(view))) else {
            return;
        };
        match &self.away {
            Some(online) => online.resize(grid),
            None => self.home.tell(StationMessage::Grid(grid)),
        }
    }

    /// Starts on the cup of the next race. Without effect unless this station decides, and no race is
    /// under way.
    pub fn start(&mut self) {
        let cup = self.cup().clone();
        self.start_on(&cup);
    }

    pub(crate) fn start_on(&mut self, cup: &CupId) {
        let cup = cup.clone();
        match &self.away {
            Some(online) => online.start(cup),
            None => self.home.tell(StationMessage::Start(cup)),
        }
    }

    /// Races on a track of the players of this screen, who are all in front of it: nobody votes.
    /// Without effect away from home, or while a race is under way.
    #[allow(dead_code)]
    pub(crate) fn start_own(&mut self, road: Road) {
        if self.away.is_some() {
            return;
        }
        let home = &mut self.home;
        match home.room.start_on(home.station, road.clone()) {
            Ok(()) => self.own = Some(road),
            Err(refusal) => debug!("the room refuses: {refusal}"),
        }
    }

    /// Goes out of the race, and stays in the room. The others go on, unless this station decides for
    /// them.
    pub fn leave_race(&mut self) {
        let Some(race) = self.race().map(|race| race.id) else {
            return;
        };
        match &self.away {
            Some(online) => {
                if self.decides() {
                    online.back_to_lobby();
                } else {
                    online.leave_race();
                }
                self.left = Some(race);
            }
            None => self.go_home(),
        }
    }

    /// Reads again what the room is.
    pub fn refresh(&mut self) {
        match &self.away {
            None => self.view = self.home.room.view(self.home.station),
            Some(online) => match online.link() {
                Link::Connecting => {}
                Link::Open { room, .. } => self.view = Some(room),
                Link::Refused(_) => self.view = None,
            },
        }
    }

    /// Runs one tick of what comes before a race. The server does it for its rooms.
    pub(crate) fn wait(&mut self) {
        if self.away.is_none() && self.home.room.is_in_lobby() {
            self.home.room.tick();
        }
    }

    /// Runs one tick of a race, with what the local players ask.
    pub(crate) fn run(
        &mut self,
        prediction: &mut Prediction,
        players: &[Option<DriveInput>],
    ) -> Progress {
        let Some(online) = &self.away else {
            return self.home.run(prediction, players);
        };
        if let Some(state) = online.take_state()
            && let Err(e) = prediction.receive(&state)
        {
            warn!("the server sent a state that cannot be used: {e}");
        }
        let progress = prediction.drive(players);
        // Every other tick, each datagram repeating what the server may lack.
        if prediction.race().tick().count().is_multiple_of(2)
            && let Some(inputs) = prediction.outgoing()
        {
            online.drive(inputs);
        }
        progress
    }

    /// How fast ticks have to follow each other.
    pub(crate) fn speed(&self, prediction: &Prediction) -> f64 {
        match self.away {
            Some(_) => prediction.speed(),
            None => 1.0,
        }
    }
}

/// Those of every station of the room.
pub(crate) fn players(view: &RoomView) -> usize {
    view.crews().sum()
}

impl Home {
    fn with(courses: &Courses, chance: Chance) -> Result<Self, Box<dyn Error>> {
        let mut room = Room::new(courses, Lots::new(chance.0));
        let station = room.enter(KEY)?;
        Ok(Self { room, station })
    }

    fn tell(&mut self, message: StationMessage) {
        if let Err(refusal) = self.room.receive(self.station, message) {
            debug!("the room refuses: {refusal}");
        }
    }

    /// The room answers within the tick, so nothing is ever corrected.
    fn run(&mut self, prediction: &mut Prediction, players: &[Option<DriveInput>]) -> Progress {
        // The next race waits for the screen that shows it.
        if self.room.race() != prediction.id() {
            return Progress::Waiting;
        }
        let progress = prediction.drive(players);
        if let Some(inputs) = prediction.outgoing() {
            self.room.drive(self.station, &inputs);
        }
        self.room.tick();
        if let Some(state) = self.room.state(self.station)
            && let Err(e) = prediction.receive(&state)
        {
            error!("the room lost the race: {e}");
        }
        progress
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::choice::Steps;
    use crate::choice::tests::offer_of;

    #[test]
    fn another_cup_keeps_the_grid_and_waits_for_the_next_race() {
        let offer = offer_of(3, Steps::OnlyChoices);
        let mut table = Table::new(&offer, Chance(1)).unwrap();
        let ids: Vec<_> = offer.cups().map(|cup| cup.id.clone()).collect();
        let sources: Vec<_> = offer.cups().map(|cup| &cup.first().source).collect();
        assert_eq!((table.cup(), table.track()), (&ids[0], sources[0].as_str()));
        table.resize(-4);
        table.choose(&ids[2]);
        assert_eq!((table.cup(), table.track()), (&ids[2], sources[2].as_str()));
        assert_eq!(table.view().unwrap().grid.get(), GRID_PLACES - 4);

        let wish = sim::Wish {
            vehicle: Some(sim::Vehicle::Tractor),
            ..sim::Wish::default()
        };
        table.bring(vec![Player {
            wish,
            ..Player::default()
        }]);
        table.start();
        table.choose(&ids[0]);
        assert_eq!(table.race().unwrap().grid.entrants()[0], wish.at(0));
        assert_eq!(table.track(), sources[2], "the race goes on");
        assert_eq!(table.cup(), &ids[0]);
    }

    #[test]
    fn the_players_race_on_their_own_track() {
        let offer = offer_of(2, Steps::OnlyChoices);
        let mut table = Table::new(&offer, Chance(1)).unwrap();
        table.bring(vec![Player::default(); 2]);
        let source = format!("# Mine\n{}", offer.cup().first().source);
        table.start_own(Road::read(&source).unwrap());
        table.refresh();
        let race = table.race().unwrap();
        assert_eq!((race.track.as_str(), race.karts), (source.as_str(), 2));
        let own = table.own.as_ref().unwrap().track();
        assert!(std::ptr::eq(&**own, table.setup(race).unwrap().track()));
        table.leave_race();
        assert_eq!(table.track(), offer.cup().first().source);
    }

    #[test]
    fn a_race_starts_from_the_track_that_the_game_has_read() {
        let offer = offer_of(3, Steps::OnlyChoices);
        let mut table = Table::new(&offer, Chance(1)).unwrap();
        table.choose(&offer.cups().nth(2).unwrap().id.clone());
        table.bring(vec![Player::default()]);
        table.start();
        table.refresh();
        let mut race = table.race().unwrap().clone();
        let known = |table: &Table, race: &RaceView| {
            let setup = table.setup(race).unwrap();
            assert_eq!(setup.source(), race.track);
            assert_eq!(setup.entrants(), &race.grid);
            let mut courses = offer.cups().filter_map(|cup| table.courses.find(&cup.id));
            courses.any(|course| std::ptr::eq(&**course.road().track(), setup.track()))
        };
        assert!(known(&table, &race));

        race.track.push('\n');
        assert!(!known(&table, &race), "the room has a file of its own");
        race.track = "nothing".into();
        assert!(table.setup(&race).is_err());
    }
}
