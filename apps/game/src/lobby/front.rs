//! What the menu shows, and what each press changes. Knows neither the devices nor the room.

use std::ops::Range;
use std::time::Duration;

use bevy::prelude::Resource;
use protocol::invitation::RoomCode;
use sim::{Driver, Entrant, Vehicle, Wish};
use sound::Touch;

use crate::choice::Steps;
use crate::menu::Page;
use crate::settings::Row;

/// How long the key that asked to leave is held before the game closes.
pub(crate) const HOLD: Duration = Duration::from_secs(1);
/// Letters in a line of the grid that a gamepad chooses from.
pub(crate) const LINE: usize = 8;
/// Cards of a step that are seen together.
pub(crate) const LEAF: usize = 6;
/// Tracks of the first tile that are seen together.
pub(crate) const BAND: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq, Resource)]
pub enum Front {
    Tiles(Tile),
    Settings(Row),
    /// The race is being chosen, one step after the other.
    Choosing(Card),
    /// Players choose from a shelf, all at the same time.
    Garage(Rack),
    /// The races that are over, on one of them.
    Races(usize),
    /// The code of a room is being typed.
    Code(Draft),
    Leaving {
        from: Tile,
        answer: Answer,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tile {
    #[default]
    Play,
    /// The cell of the first tile for whoever is ready without a vote.
    Ready,
    /// Where players choose what they drive and who they are.
    Garage,
    /// The button on the first tile, which shows the races that are over.
    Races,
    /// Once in a room, both halves are one tile that leaves it.
    Online(Entrance),
    Settings,
    /// The label of a newer release, when there is one.
    Update,
}

/// A card of a step, by its place in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Mode(usize),
    /// Of a Grand Prix.
    Cup(usize),
}

/// A shelf of the garage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rack {
    Vehicles,
    Drivers,
}

/// What a player takes from a shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    Vehicle(Vehicle),
    Driver(Driver),
}

impl Rack {
    pub(crate) const ALL: [Self; 2] = [Self::Vehicles, Self::Drivers];

    pub(crate) fn other(self) -> Self {
        match self {
            Self::Vehicles => Self::Drivers,
            Self::Drivers => Self::Vehicles,
        }
    }

    /// In the order they are seen.
    pub(crate) fn picks(self) -> Vec<Pick> {
        match self {
            Self::Vehicles => Vehicle::ALL.iter().copied().map(Pick::Vehicle).collect(),
            Self::Drivers => Driver::ALL.iter().copied().map(Pick::Driver).collect(),
        }
    }

    /// The one that this entrant has.
    pub(crate) fn pick_of(self, entrant: Entrant) -> Pick {
        match self {
            Self::Vehicles => Pick::Vehicle(entrant.vehicle),
            Self::Drivers => Pick::Driver(entrant.driver),
        }
    }
}

impl Pick {
    pub(crate) fn rack(self) -> Rack {
        match self {
            Self::Vehicle(_) => Rack::Vehicles,
            Self::Driver(_) => Rack::Drivers,
        }
    }

    pub(crate) fn wished(self, wish: Wish) -> Wish {
        match self {
            Self::Vehicle(vehicle) => Wish {
                vehicle: Some(vehicle),
                ..wish
            },
            Self::Driver(driver) => Wish {
                driver: Some(driver),
                ..wish
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Entrance {
    #[default]
    Create,
    Join,
}

/// To the question that comes before the game closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Stay,
    Leave,
    /// The key that asked is held again, since this moment.
    Holding(Duration),
}

/// What is typed of a code, always shorter than one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    letters: String,
    /// In the grid.
    at: usize,
}

impl Draft {
    pub(crate) fn letters(&self) -> &str {
        &self.letters
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Left,
    Right,
    Up,
    Down,
}

/// Where the room of this station is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Room {
    /// Here, without a server to go to.
    Stranded,
    Home,
    /// On the server, where this station has its say.
    Member,
    /// On the server, where another station decides.
    Guest,
    /// The server said no, which the tile of the room tells until a race starts here or it is left.
    Refused,
}

/// How the tiles are arranged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Columns {
    One,
    #[default]
    Two,
}

/// How many cards each step has, and the chosen ones.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Offered {
    pub(crate) steps: Steps,
    pub(crate) modes: usize,
    pub(crate) cups: usize,
    pub(crate) cup: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Around {
    pub(crate) room: Room,
    pub(crate) offered: Offered,
    /// How many are over and can be seen again.
    pub(crate) races: usize,
    /// Whether a press on a race votes for it, instead of starting it.
    pub(crate) votes: bool,
    pub(crate) columns: Columns,
    /// Whether players can get a newer release.
    pub(crate) has_update: bool,
    /// Whether those of the last race are still on the first tile.
    pub(crate) has_results: bool,
    pub(crate) now: Duration,
}

/// The tile that shows the code of the room.
const IN_ROOM: Tile = Tile::Online(Entrance::Create);

/// What the mouse can be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Goal {
    Tile(Tile),
    Karts(isize),
    /// Those of the last race.
    Results,
    /// The cell of a cup on the first tile, by its place.
    Cup(usize),
    Card(Card),
    Race(usize),
    /// The button of this race.
    Keep(usize),
    /// Other cards of the same step, or other races.
    Leaf(Way),
    Rack(Rack),
    Pick(Pick),
    /// The portrait of a player of this screen, by their rank here.
    Portrait(usize),
    Row(Row),
    Page(Page),
    Stay,
    Leave,
    /// Of the grid of letters.
    Letter(usize),
    /// The code of the room.
    Code,
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Move(Way),
    Press,
    Back,
    /// The key of [`Act::Back`] is let go, or the window loses it.
    LetGo,
    Start,
    Ready,
    Karts(isize),
    Page,
    Create,
    Join,
    Settings,
    Garage,
    Write(char),
    /// What the clipboard holds, before it is read.
    Paste,
    /// The whole code at once.
    Enter(RoomCode),
    Erase,
    Point(Goal),
    Click(Goal),
}

/// What the rest of the game has to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    /// Races on this cup, by its place, or votes for it.
    Start(usize),
    /// Shows this cup, and races on it next where nobody votes.
    Aim(usize),
    /// Whoever asks is ready, or takes it back.
    Ready,
    /// Whoever asks is ready without a vote, or takes it back.
    Abstain,
    /// The results of the last race.
    PutAway,
    Karts(isize),
    Turn(Row, i8),
    /// Whoever has no player yet gets one, who chooses there.
    EnterGarage,
    /// The mouse chooses there for this player of the screen.
    Dress(usize),
    /// The player of this device takes what is beside theirs on this shelf, or this one.
    Browse(Rack, Way),
    Take(Pick),
    /// Shows a race again, by its place.
    Watch(usize),
    /// Keeps a race for good, or not any more.
    Keep(usize),
    Create,
    Enter(RoomCode),
    CopyCode,
    LeaveRoom,
    /// Shows where the newest release is.
    Download,
    Quit,
}

impl Order {
    /// Refused once the next race is drawn.
    pub(crate) fn changes_the_race(self) -> bool {
        matches!(
            self,
            Self::Start(_) | Self::Aim(_) | Self::Ready | Self::Abstain | Self::Karts(_)
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reply {
    pub(crate) order: Option<Order>,
    pub(crate) touch: Option<Touch>,
}

impl Reply {
    const NOTHING: Self = Self {
        order: None,
        touch: None,
    };

    fn heard(touch: Touch) -> Self {
        Self {
            touch: Some(touch),
            ..Self::NOTHING
        }
    }

    fn ask(order: Order, touch: Touch) -> Self {
        Self {
            order: Some(order),
            touch: Some(touch),
        }
    }
}

impl Default for Front {
    fn default() -> Self {
        Self::Tiles(Tile::default())
    }
}

impl Tile {
    /// Whether it is on the first tile, or is it.
    pub(crate) fn is_on_the_race(self) -> bool {
        matches!(self, Self::Play | Self::Ready | Self::Races)
    }

    fn beside(self, way: Way, around: Around) -> Option<Self> {
        use Entrance::{Create, Join};
        use Way::{Down, Left, Right, Up};
        let has_halves = matches!(around.room, Room::Home | Room::Stranded);
        match (self, way) {
            (Self::Online(Create), Right) if has_halves => return Some(Self::Online(Join)),
            (Self::Online(Join), Left) if has_halves => return Some(Self::Online(Create)),
            (Self::Play, Right) if around.votes => return Some(Self::Ready),
            (Self::Ready, Left) => return Some(Self::Play),
            (Self::Play | Self::Ready, Up) if around.has_update => return Some(Self::Update),
            _ => {}
        }
        match (around.columns, self, way) {
            (_, Self::Play | Self::Ready, Down) | (Columns::One, Self::Online(_), Up) => {
                Some(Self::Races)
            }
            (_, Self::Races, Up) | (Columns::Two, Self::Online(_) | Self::Garage, Left) => {
                Some(Self::Play)
            }
            (Columns::Two, Self::Races, Right) => Some(Self::Garage),
            (Columns::Two, Self::Play | Self::Ready, Right) | (Columns::One, Self::Races, Down) => {
                Some(Self::Online(Create))
            }
            (Columns::Two, Self::Online(_), Up) if around.has_update => Some(Self::Update),
            (Columns::One, Self::Update, Down) | (Columns::Two, Self::Update, Left) => {
                Some(Self::Play)
            }
            (Columns::Two, Self::Update, Down) => Some(Self::Online(Create)),
            (_, Self::Online(Join), Down) if has_halves => Some(Self::Settings),
            (_, Self::Online(_), Down) | (_, Self::Settings, Left) => Some(Self::Garage),
            (_, Self::Garage, Right) => Some(Self::Settings),
            (_, Self::Settings, Up) if has_halves => Some(Self::Online(Join)),
            (_, Self::Garage | Self::Settings, Up) => Some(Self::Online(Create)),
            _ => None,
        }
    }
}

impl Card {
    pub(crate) fn at(self) -> usize {
        match self {
            Self::Mode(at) | Self::Cup(at) => at,
        }
    }

    /// Another one of the same step.
    fn with(self, at: usize) -> Self {
        match self {
            Self::Mode(_) => Self::Mode(at),
            Self::Cup(_) => Self::Cup(at),
        }
    }

    /// Cards are seen a few at a time. Which of these groups it is in.
    pub(crate) fn leaf(self) -> usize {
        self.at() / LEAF
    }

    fn beside(self, way: Way, around: Around) -> Option<Self> {
        let next = beside(self.at(), around.offered.count(self), way, around.columns);
        next.map(|at| self.with(at))
    }

    fn turned(self, way: Way, around: Around) -> Option<Self> {
        let next = turned(self.at(), around.offered.count(self), LEAF, way);
        next.map(|at| self.with(at))
    }
}

/// The place of the card beside this one, among as many.
fn beside(at: usize, count: usize, way: Way, columns: Columns) -> Option<usize> {
    let first = at / LEAF * LEAF;
    let line = line(LEAF.min(count.checked_sub(first)?), columns);
    let next = match way {
        Way::Left => at.checked_sub(1),
        Way::Right => Some(at + 1),
        Way::Up => at.checked_sub(line).filter(|at| *at >= first),
        Way::Down => Some(at + line).filter(|at| *at < first + LEAF),
    };
    next.filter(|at| *at < count)
}

/// The place of the first card of the next leaf, or of the one before.
fn turned(at: usize, count: usize, held: usize, way: Way) -> Option<usize> {
    let leaf = match way {
        Way::Left | Way::Up => (at / held).checked_sub(1)?,
        Way::Right | Way::Down => at / held + 1,
    };
    Some(leaf * held).filter(|at| *at < count)
}

/// The cards of a leaf that holds this many, and whether others are on its left and on its right if
/// there are any.
pub(super) fn opened(leaf: usize, cards: usize, held: usize) -> (Range<usize>, Option<[bool; 2]>) {
    let first = leaf * held;
    let end = cards.min(first + held);
    let sides = [first > 0, end < cards];
    (first..end, sides.contains(&true).then_some(sides))
}

/// How many cards are side by side when this many are seen.
pub(crate) fn line(cards: usize, columns: Columns) -> usize {
    match (columns, cards) {
        (_, 0 | 1) => 1,
        (Columns::Two, 2..=4) => 2,
        (Columns::Two, 5 | 6) => 3,
        (Columns::Two, _) => 5,
        (Columns::One, 2 | 3) => 1,
        (Columns::One, _) => 2,
    }
}

impl Offered {
    /// Of the step of this card.
    fn count(self, card: Card) -> usize {
        match card {
            Card::Mode(_) => self.modes,
            Card::Cup(_) => self.cups,
        }
    }

    /// The cup beside the one that is aimed at.
    fn beside(self, way: Way) -> Option<usize> {
        match way {
            Way::Left => self.cup.checked_sub(1),
            Way::Right => Some(self.cup + 1).filter(|cup| *cup < self.cups),
            Way::Up | Way::Down => None,
        }
    }

    /// The steps that are seen, each on what was chosen last.
    pub(crate) fn seen(self) -> impl DoubleEndedIterator<Item = Card> {
        let steps = [Card::Mode(0), Card::Cup(self.cup)];
        let seen = match self.steps {
            Steps::Skipped => 0,
            Steps::All => steps.len(),
        };
        steps.into_iter().take(seen)
    }

    fn step_after(self, card: Card) -> Option<Card> {
        let mut seen = self.seen();
        seen.by_ref().find(|seen| is_same_step(*seen, card))?;
        seen.next()
    }

    fn step_before(self, card: Card) -> Option<Card> {
        let mut seen = self.seen().rev();
        seen.by_ref().find(|seen| is_same_step(*seen, card))?;
        seen.next()
    }
}

fn is_same_step(a: Card, b: Card) -> bool {
    std::mem::discriminant(&a) == std::mem::discriminant(&b)
}

impl Front {
    pub(crate) fn act(&mut self, act: Act, around: Around) -> Reply {
        match act {
            Act::Start => return self.start(around.offered.cup, around),
            Act::Ready => return Reply::ask(Order::Ready, Touch::Press),
            Act::Click(Goal::Portrait(player)) => {
                *self = Self::Garage(Rack::Vehicles);
                return Reply::ask(Order::Dress(player), Touch::Press);
            }
            _ => {}
        }
        match self {
            Self::Tiles(tile) => {
                let tile = *tile;
                self.on_tiles(tile, act, around)
            }
            Self::Settings(row) => {
                let row = *row;
                self.on_settings(row, act)
            }
            Self::Choosing(card) => {
                let card = *card;
                self.on_steps(card, act, around)
            }
            Self::Garage(rack) => {
                let rack = *rack;
                self.on_garage(rack, act)
            }
            Self::Races(at) => {
                let at = *at;
                self.on_races(at, act, around)
            }
            Self::Code(_) => self.on_code(act),
            Self::Leaving { from, answer } => {
                let (from, answer) = (*from, *answer);
                self.on_leaving(from, answer, act, around.now)
            }
        }
    }

    /// The game closes once the key was held for long enough.
    pub(crate) fn wait(&self, now: Duration) -> Option<Order> {
        (self.held(now)? >= 1.0).then_some(Order::Quit)
    }

    /// How much of the hold is done, from 0 to 1.
    pub(crate) fn held(&self, now: Duration) -> Option<f32> {
        match self {
            Self::Leaving {
                answer: Answer::Holding(since),
                ..
            } => Some(now.saturating_sub(*since).div_duration_f32(HOLD).min(1.0)),
            _ => None,
        }
    }

    /// Whether this is the one that a press would act on.
    pub(crate) fn is_on(&self, goal: Goal) -> bool {
        match (self, goal) {
            (Self::Tiles(on), Goal::Tile(tile)) => *on == tile,
            (Self::Settings(on), Goal::Row(row)) => *on == row,
            (Self::Settings(on), Goal::Page(page)) => Page::of(*on) == page,
            (Self::Garage(on), Goal::Rack(rack)) => *on == rack,
            (Self::Choosing(on), Goal::Card(card)) => *on == card,
            (Self::Races(on), Goal::Race(at)) => *on == at,
            (Self::Code(draft), Goal::Letter(at)) => draft.at == at,
            (Self::Leaving { answer, .. }, Goal::Stay) => *answer == Answer::Stay,
            (Self::Leaving { answer, .. }, Goal::Leave) => *answer != Answer::Stay,
            _ => false,
        }
    }

    fn start(&mut self, cup: usize, around: Around) -> Reply {
        *self = Self::Tiles(Tile::Play);
        let touch = if around.votes {
            Touch::Press
        } else {
            Touch::Start
        };
        Reply::ask(Order::Start(cup), touch)
    }

    fn go(&mut self, front: Self, touch: Touch) -> Reply {
        *self = front;
        Reply::heard(touch)
    }

    fn on_tiles(&mut self, tile: Tile, act: Act, around: Around) -> Reply {
        let is_on_the_race = tile.is_on_the_race();
        let offered = around.offered;
        match act {
            Act::Move(way) if tile == Tile::Play && offered.beside(way).is_some() => Reply {
                order: offered.beside(way).map(Order::Aim),
                touch: Some(Touch::Move),
            },
            Act::Move(way) => match tile.beside(way, around) {
                Some(tile) => self.go(Self::Tiles(tile), Touch::Move),
                None => Reply::NOTHING,
            },
            Act::Point(Goal::Tile(other)) if other != tile => {
                self.go(Self::Tiles(other), Touch::Move)
            }
            Act::Point(Goal::Cup(cup)) if tile != Tile::Play || cup != offered.cup => {
                *self = Self::Tiles(Tile::Play);
                Reply::ask(Order::Aim(cup), Touch::Move)
            }
            Act::Click(Goal::Cup(cup)) => self.start(cup, around),
            Act::Click(Goal::Leaf(way)) => match turned(offered.cup, offered.cups, BAND, way) {
                Some(cup) => {
                    *self = Self::Tiles(Tile::Play);
                    Reply::ask(Order::Aim(cup), Touch::Move)
                }
                None => Reply::NOTHING,
            },
            Act::Point(Goal::Code) => self.on_tiles(tile, Act::Point(Goal::Tile(IN_ROOM)), around),
            Act::Click(Goal::Code) if matches!(around.room, Room::Member | Room::Guest) => {
                *self = Self::Tiles(IN_ROOM);
                Reply::ask(Order::CopyCode, Touch::Press)
            }
            Act::Click(Goal::Tile(tile)) => {
                *self = Self::Tiles(tile);
                self.press(tile, around)
            }
            Act::Press => self.press(tile, around),
            Act::Click(Goal::Karts(more)) => {
                *self = Self::Tiles(Tile::Play);
                resize(more, around)
            }
            Act::Karts(more) if is_on_the_race => resize(more, around),
            Act::Create if around.room == Room::Home => {
                self.press(Tile::Online(Entrance::Create), around)
            }
            Act::Join if around.room != Room::Stranded => {
                self.go(Self::Code(Draft::default()), Touch::Press)
            }
            Act::Create | Act::Join => Reply::heard(Touch::Refused),
            Act::Settings => self.go(Self::Settings(Page::Game.first()), Touch::Press),
            Act::Garage => self.press(Tile::Garage, around),
            Act::Point(Goal::Results) if !is_on_the_race => {
                self.go(Self::Tiles(Tile::Play), Touch::Move)
            }
            Act::Click(Goal::Results) => Reply::ask(Order::PutAway, Touch::Back),
            Act::Back | Act::Click(Goal::Back) if is_on_the_race && around.has_results => {
                Reply::ask(Order::PutAway, Touch::Back)
            }
            Act::Back | Act::Click(Goal::Back) => {
                let answer = Answer::Stay;
                self.go(Self::Leaving { from: tile, answer }, Touch::Back)
            }
            _ => Reply::NOTHING,
        }
    }

    fn press(&mut self, tile: Tile, around: Around) -> Reply {
        match (tile, around.room) {
            (Tile::Play, Room::Stranded | Room::Home | Room::Refused) => {
                match around.offered.seen().next() {
                    Some(card) => self.go(Self::Choosing(card), Touch::Press),
                    None => self.start(around.offered.cup, around),
                }
            }
            (Tile::Play, _) => self.start(around.offered.cup, around),
            (Tile::Ready, _) => Reply::ask(Order::Abstain, Touch::Press),
            (Tile::Garage, _) => {
                *self = Self::Garage(Rack::Vehicles);
                Reply::ask(Order::EnterGarage, Touch::Press)
            }
            (Tile::Races, _) => self.go(Self::Races(0), Touch::Press),
            (Tile::Settings, _) => self.go(Self::Settings(Page::Game.first()), Touch::Press),
            (Tile::Update, _) => Reply::ask(Order::Download, Touch::Press),
            (Tile::Online(_), Room::Stranded) => Reply::heard(Touch::Refused),
            (Tile::Online(Entrance::Create), Room::Home) => {
                *self = Self::Tiles(Tile::Play);
                Reply::ask(Order::Create, Touch::Press)
            }
            (Tile::Online(Entrance::Join), Room::Home) => {
                self.go(Self::Code(Draft::default()), Touch::Press)
            }
            (Tile::Online(_), Room::Member | Room::Guest | Room::Refused) => {
                Reply::ask(Order::LeaveRoom, Touch::Back)
            }
        }
    }

    fn on_steps(&mut self, card: Card, act: Act, around: Around) -> Reply {
        let next = match act {
            Act::Move(way) => card.beside(way, around),
            Act::Point(Goal::Card(other)) => Some(other).filter(|other| *other != card),
            Act::Page => card
                .turned(Way::Right, around)
                .or(Some(card.with(0)))
                .filter(|other| other.leaf() != card.leaf()),
            Act::Click(Goal::Leaf(way)) => card.turned(way, around),
            Act::Press => return self.pick(card, around),
            Act::Click(Goal::Card(card)) => return self.pick(card, around),
            Act::Back | Act::Click(Goal::Back) => {
                let front = match around.offered.step_before(card) {
                    Some(card) => Self::Choosing(card),
                    None => Self::Tiles(Tile::Play),
                };
                return self.go(front, Touch::Back);
            }
            _ => None,
        };
        match next {
            Some(card) => self.go(Self::Choosing(card), Touch::Move),
            None => Reply::NOTHING,
        }
    }

    fn pick(&mut self, card: Card, around: Around) -> Reply {
        if let Some(card) = around.offered.step_after(card) {
            return self.go(Self::Choosing(card), Touch::Press);
        }
        let cup = match card {
            Card::Mode(_) => around.offered.cup,
            Card::Cup(cup) => cup,
        };
        self.start(cup, around)
    }

    fn on_garage(&mut self, rack: Rack, act: Act) -> Reply {
        match act {
            Act::Move(way) => Reply::ask(Order::Browse(rack, way), Touch::Move),
            Act::Click(Goal::Pick(pick)) => Reply::ask(Order::Take(pick), Touch::Press),
            Act::Page => self.go(Self::Garage(rack.other()), Touch::Move),
            Act::Click(Goal::Rack(rack)) => self.go(Self::Garage(rack), Touch::Move),
            Act::Press if rack == Rack::Vehicles => {
                self.go(Self::Garage(Rack::Drivers), Touch::Press)
            }
            Act::Press | Act::Garage => self.go(Self::Tiles(Tile::Play), Touch::Press),
            Act::Back | Act::Click(Goal::Back) => self.go(Self::Tiles(Tile::Garage), Touch::Back),
            _ => Reply::NOTHING,
        }
    }

    fn on_races(&mut self, at: usize, act: Act, around: Around) -> Reply {
        let exists = at < around.races;
        let next = match act {
            Act::Move(way) => beside(at, around.races, way, around.columns),
            Act::Click(Goal::Leaf(way)) => turned(at, around.races, LEAF, way),
            Act::Point(Goal::Race(other) | Goal::Keep(other)) => {
                Some(other).filter(|other| *other != at)
            }
            Act::Press if exists => return Reply::ask(Order::Watch(at), Touch::Start),
            Act::Page | Act::Erase if exists => {
                return Reply::ask(Order::Keep(at), Touch::Press);
            }
            Act::Click(Goal::Race(at)) => {
                *self = Self::Races(at);
                return Reply::ask(Order::Watch(at), Touch::Start);
            }
            Act::Click(Goal::Keep(at)) => {
                *self = Self::Races(at);
                return Reply::ask(Order::Keep(at), Touch::Press);
            }
            Act::Back | Act::Click(Goal::Back) => {
                return self.go(Self::Tiles(Tile::Races), Touch::Back);
            }
            _ => None,
        };
        match next {
            Some(at) => self.go(Self::Races(at), Touch::Move),
            None => Reply::NOTHING,
        }
    }

    fn on_settings(&mut self, row: Row, act: Act) -> Reply {
        match act {
            Act::Move(Way::Up) => self.go(Self::Settings(row.beside(-1)), Touch::Move),
            Act::Move(Way::Down) => self.go(Self::Settings(row.beside(1)), Touch::Move),
            Act::Move(Way::Left) => Reply::ask(Order::Turn(row, -1), Touch::Move),
            Act::Move(Way::Right) => Reply::ask(Order::Turn(row, 1), Touch::Move),
            Act::Point(Goal::Row(other)) if other != row => {
                self.go(Self::Settings(other), Touch::Move)
            }
            Act::Press if !row.has_slider() => Reply::ask(Order::Turn(row, 1), Touch::Press),
            Act::Click(Goal::Row(row)) => {
                *self = Self::Settings(row);
                self.on_settings(row, Act::Press)
            }
            Act::Page => self.go(Self::Settings(Page::of(row).other().first()), Touch::Move),
            Act::Click(Goal::Page(page)) => self.go(Self::Settings(page.first()), Touch::Move),
            Act::Back | Act::Settings | Act::Click(Goal::Back) => {
                self.go(Self::Tiles(Tile::Settings), Touch::Back)
            }
            _ => Reply::NOTHING,
        }
    }

    fn on_code(&mut self, act: Act) -> Reply {
        let Self::Code(draft) = self else {
            return Reply::NOTHING;
        };
        match act {
            Act::Move(way) => {
                let last = RoomCode::DIGITS.len();
                draft.at = (draft.at
                    + match way {
                        Way::Left => last - 1,
                        Way::Right => 1,
                        Way::Up => last - LINE,
                        Way::Down => LINE,
                    })
                    % last;
                Reply::heard(Touch::Move)
            }
            Act::Point(Goal::Letter(at)) if at != draft.at => {
                draft.at = at;
                Reply::heard(Touch::Move)
            }
            Act::Press => {
                let letter = char::from(RoomCode::DIGITS[draft.at]);
                self.on_code(Act::Write(letter))
            }
            Act::Click(Goal::Letter(at)) => {
                draft.at = at;
                self.on_code(Act::Press)
            }
            Act::Write('-' | ' ') => Reply::NOTHING,
            Act::Write(letter) => {
                let Some(digit) = RoomCode::digit(letter) else {
                    return Reply::heard(Touch::Refused);
                };
                draft.letters.push(digit);
                match draft.letters.parse() {
                    Ok(code) => self.on_code(Act::Enter(code)),
                    Err(_) => Reply::heard(Touch::Press),
                }
            }
            Act::Enter(code) => {
                *self = Self::Tiles(Tile::Play);
                Reply::ask(Order::Enter(code), Touch::Press)
            }
            Act::Erase => Reply::heard(match draft.letters.pop() {
                Some(_) => Touch::Back,
                None => Touch::Refused,
            }),
            Act::Back | Act::Click(Goal::Back) => {
                self.go(Self::Tiles(Tile::Online(Entrance::Join)), Touch::Back)
            }
            _ => Reply::NOTHING,
        }
    }

    fn on_leaving(&mut self, from: Tile, answer: Answer, act: Act, now: Duration) -> Reply {
        if let Answer::Holding(_) = answer {
            return match act {
                Act::LetGo => self.go(Self::Tiles(from), Touch::Back),
                _ => Reply::NOTHING,
            };
        }
        let chosen = match act {
            Act::Move(Way::Left | Way::Up) | Act::Point(Goal::Stay) => Answer::Stay,
            Act::Move(Way::Right | Way::Down) | Act::Point(Goal::Leave) => Answer::Leave,
            Act::Back => Answer::Holding(now),
            Act::Press if answer == Answer::Leave => return Reply::ask(Order::Quit, Touch::Press),
            Act::Click(Goal::Leave) => return Reply::ask(Order::Quit, Touch::Press),
            Act::Press | Act::Click(Goal::Stay | Goal::Back) => {
                return self.go(Self::Tiles(from), Touch::Back);
            }
            _ => return Reply::NOTHING,
        };
        if chosen == answer {
            return Reply::NOTHING;
        }
        let answer = chosen;
        self.go(Self::Leaving { from, answer }, Touch::Move)
    }
}

fn resize(more: isize, around: Around) -> Reply {
    match around.room {
        Room::Guest | Room::Refused => Reply::heard(Touch::Refused),
        _ => Reply::ask(Order::Karts(more), Touch::Move),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CREATE: Front = Front::Tiles(Tile::Online(Entrance::Create));
    const JOIN: Front = Front::Tiles(Tile::Online(Entrance::Join));
    const PLAY: Front = Front::Tiles(Tile::Play);
    const READY: Front = Front::Tiles(Tile::Ready);
    const GARAGE: Front = Front::Tiles(Tile::Garage);
    const RACES: Front = Front::Tiles(Tile::Races);
    const SETTINGS: Front = Front::Tiles(Tile::Settings);

    /// What players have today.
    const ONE: Offered = Offered {
        steps: Steps::Skipped,
        modes: 1,
        cups: 1,
        cup: 0,
    };

    fn around(room: Room) -> Around {
        Around {
            room,
            offered: ONE,
            races: 0,
            votes: false,
            columns: Columns::Two,
            has_update: false,
            has_results: false,
            now: Duration::from_secs(5),
        }
    }

    fn after(mut front: Front, acts: &[Act], room: Room) -> (Front, Option<Order>) {
        let replies = acts.iter().map(|act| front.act(*act, around(room)).order);
        let order = replies.last().flatten();
        (front, order)
    }

    #[test]
    fn a_press_acts_on_one_goal_of_the_screen() {
        let draft = |at| {
            Front::Code(Draft {
                at,
                ..Draft::default()
            })
        };
        let leaving = |answer| Front::Leaving {
            from: Tile::Play,
            answer,
        };
        let held = Answer::Holding(Duration::ZERO);
        let goals = [
            Goal::Tile(Tile::Play),
            Goal::Tile(Tile::Settings),
            Goal::Tile(Tile::Garage),
            Goal::Row(Row::Language),
            Goal::Row(Row::Volume),
            Goal::Letter(0),
            Goal::Letter(3),
            Goal::Stay,
            Goal::Leave,
            Goal::Karts(1),
            Goal::Back,
        ];
        for (front, on) in [
            (PLAY, goals[0]),
            (SETTINGS, goals[1]),
            (GARAGE, goals[2]),
            (Front::Settings(Row::Language), goals[3]),
            (Front::Settings(Row::Volume), goals[4]),
            (draft(0), goals[5]),
            (draft(3), goals[6]),
            (leaving(Answer::Stay), goals[7]),
            (leaving(held), goals[8]),
        ] {
            for goal in goals {
                assert_eq!(front.is_on(goal), goal == on, "{front:?} {goal:?}");
            }
        }
        for page in Page::ALL {
            let front = Front::Settings(page.rows()[0]);
            assert!(front.is_on(Goal::Page(page)));
            assert!(!front.is_on(Goal::Page(page.other())));
        }
    }

    #[test]
    fn the_results_are_put_away_before_the_game_is_left() {
        let around = Around {
            has_results: true,
            ..around(Room::Home)
        };
        for way_out in [Act::Back, Act::Click(Goal::Back), Act::Click(Goal::Results)] {
            for tile in [Tile::Play, Tile::Ready, Tile::Races] {
                let mut front = Front::Tiles(tile);
                assert_eq!(front.act(way_out, around).order, Some(Order::PutAway));
                assert_eq!(front, Front::Tiles(tile));
            }
        }
        let mut front = SETTINGS;
        assert_eq!(front.act(Act::Point(Goal::Results), around).order, None);
        assert_eq!(front, PLAY, "whoever aims at them can press the key");
        for (mut front, has_results) in [(SETTINGS, true), (PLAY, false)] {
            let around = Around {
                has_results,
                ..around
            };
            assert_eq!(front.act(Act::Back, around).order, None);
            assert!(matches!(front, Front::Leaving { .. }));
        }
    }

    #[test]
    fn arrows_reach_every_tile_in_both_shapes() {
        use Way::{Down, Left, Right, Up};
        let wide = [
            (PLAY, Right, CREATE),
            (CREATE, Right, JOIN),
            (JOIN, Left, CREATE),
            (CREATE, Left, PLAY),
            (PLAY, Down, RACES),
            (RACES, Up, PLAY),
            (RACES, Right, GARAGE),
            (RACES, Left, RACES),
            (GARAGE, Up, CREATE),
            (GARAGE, Left, PLAY),
            (GARAGE, Down, GARAGE),
            (SETTINGS, Right, SETTINGS),
        ];
        let narrow = [
            (PLAY, Down, RACES),
            (RACES, Down, CREATE),
            (RACES, Up, PLAY),
            (CREATE, Up, RACES),
            (CREATE, Right, JOIN),
            (JOIN, Left, CREATE),
            (GARAGE, Left, GARAGE),
            (SETTINGS, Down, SETTINGS),
            (PLAY, Right, PLAY),
            (CREATE, Left, CREATE),
        ];
        let both = [
            (CREATE, Down, GARAGE),
            (JOIN, Down, SETTINGS),
            (GARAGE, Up, CREATE),
            (GARAGE, Right, SETTINGS),
            (SETTINGS, Up, JOIN),
            (SETTINGS, Left, GARAGE),
        ];
        for (columns, moves) in [(Columns::Two, &wide[..]), (Columns::One, &narrow[..])] {
            for (from, way, to) in moves.iter().chain(&both) {
                let mut front = from.clone();
                let around = Around {
                    columns,
                    ..around(Room::Home)
                };
                let reply = front.act(Act::Move(*way), around);
                assert_eq!(front, *to, "{columns:?}: {from:?} {way:?}");
                assert_eq!(reply.touch.is_some(), from != to);
            }
        }
        let (front, _) = after(CREATE, &[Act::Move(Right)], Room::Member);
        assert_eq!(front, CREATE, "a room is one tile");
        for (from, way, to) in [(SETTINGS, Up, CREATE), (JOIN, Down, GARAGE)] {
            assert_eq!(after(from, &[Act::Move(way)], Room::Member).0, to);
        }
        assert_eq!(after(JOIN, &[Act::Move(Left)], Room::Member).0, PLAY);
    }

    #[test]
    fn a_newer_release_is_above_the_tiles() {
        use Way::{Down, Left, Up};
        let update = Front::Tiles(Tile::Update);
        for (columns, moves) in [
            (Columns::Two, &[(Up, CREATE), (Left, PLAY)][..]),
            (Columns::One, &[(Up, PLAY)][..]),
        ] {
            let around = Around {
                columns,
                has_update: true,
                ..around(Room::Home)
            };
            for (way, from) in moves {
                let mut front = from.clone();
                if *way == Up {
                    front.act(Act::Move(Up), around);
                    assert_eq!(front, update, "from {from:?}");
                }
                let back = if *way == Up { Down } else { *way };
                let mut front = update.clone();
                front.act(Act::Move(back), around);
                assert_eq!(front, *from);
            }
        }
        assert_eq!(after(CREATE, &[Act::Move(Up)], Room::Home).0, CREATE);
        let click = Act::Click(Goal::Tile(Tile::Update));
        for (front, act) in [(update.clone(), Act::Press), (PLAY, click)] {
            assert_eq!(
                after(front, &[act], Room::Home),
                (update.clone(), Some(Order::Download))
            );
        }
    }

    #[test]
    fn players_choose_in_the_garage_until_they_leave_it() {
        for room in [
            Room::Stranded,
            Room::Home,
            Room::Member,
            Room::Guest,
            Room::Refused,
        ] {
            let entered = (Front::Garage(Rack::Vehicles), Some(Order::EnterGarage));
            for (front, act) in [
                (GARAGE, Act::Press),
                (SETTINGS, Act::Garage),
                (SETTINGS, Act::Click(Goal::Tile(Tile::Garage))),
            ] {
                assert_eq!(after(front, &[act], room), entered, "{act:?}");
            }
        }
        for front in [PLAY, Front::Garage(Rack::Drivers), SETTINGS] {
            let dressed = after(front, &[Act::Click(Goal::Portrait(1))], Room::Home);
            let inside = Front::Garage(Rack::Vehicles);
            assert_eq!(dressed, (inside, Some(Order::Dress(1))));
        }
        for rack in Rack::ALL {
            let here = Front::Garage(rack);
            let inside = |act| after(here.clone(), &[act], Room::Home);
            for pick in rack.picks() {
                let taken = (here.clone(), Some(Order::Take(pick)));
                assert_eq!(inside(Act::Click(Goal::Pick(pick))), taken);
            }
            let browsed = (here.clone(), Some(Order::Browse(rack, Way::Down)));
            assert_eq!(inside(Act::Move(Way::Down)), browsed);
            let other = (Front::Garage(rack.other()), None);
            for act in [Act::Page, Act::Click(Goal::Rack(rack.other()))] {
                assert_eq!(inside(act), other);
            }
            assert!(here.is_on(Goal::Rack(rack)) && !here.is_on(Goal::Rack(rack.other())));
            for act in [Act::Back, Act::Click(Goal::Back)] {
                assert_eq!(inside(act), (GARAGE, None), "{act:?}");
            }
            assert_eq!(inside(Act::Garage), (PLAY, None));
            assert_eq!(inside(Act::Start), (PLAY, Some(Order::Start(0))));
        }
        let pressed = |count| {
            after(
                Front::Garage(Rack::Vehicles),
                &[Act::Press; 2][..count],
                Room::Home,
            )
            .0
        };
        assert_eq!([1, 2].map(pressed), [Front::Garage(Rack::Drivers), PLAY]);
    }

    #[test]
    fn each_tile_does_what_it_says() {
        use Room::{Guest, Home, Member, Stranded};
        let press = |front, room| after(front, &[Act::Press], room);
        for room in [Home, Member, Stranded] {
            assert_eq!(press(PLAY, room), (PLAY, Some(Order::Start(0))));
        }
        assert_eq!(press(PLAY, Guest), (PLAY, Some(Order::Start(0))));
        for (votes, touch) in [(true, Touch::Press), (false, Touch::Start)] {
            let around = Around {
                votes,
                ..around(Member)
            };
            let reply = Front::default().act(Act::Press, around);
            assert_eq!(reply, Reply::ask(Order::Start(0), touch));
        }
        assert_eq!(press(CREATE, Home), (PLAY, Some(Order::Create)));
        assert_eq!(press(JOIN, Home), (Front::Code(Draft::default()), None));
        for front in [CREATE, JOIN] {
            assert_eq!(press(front.clone(), Stranded), (front.clone(), None));
            for room in [Member, Guest] {
                let left = (front.clone(), Some(Order::LeaveRoom));
                assert_eq!(press(front.clone(), room), left);
            }
        }
        let page = Front::Settings(Page::Game.first());
        assert_eq!(press(SETTINGS, Guest), (page.clone(), None));
        let start = |front| after(front, &[Act::Start], Home);
        for front in [SETTINGS, page, Front::Code(Draft::default())] {
            assert_eq!(start(front), (PLAY, Some(Order::Start(0))));
        }
    }

    #[test]
    fn the_mouse_chooses_then_presses() {
        let point = |mut front: Front, tile| {
            let reply = front.act(Act::Point(Goal::Tile(tile)), around(Room::Home));
            (front, reply)
        };
        assert_eq!(
            point(PLAY, Tile::Settings),
            (SETTINGS, Reply::heard(Touch::Move))
        );
        assert_eq!(
            point(SETTINGS, Tile::Settings),
            (SETTINGS, Reply::NOTHING),
            "it is chosen already"
        );
        let click = |tile| after(SETTINGS, &[Act::Click(Goal::Tile(tile))], Room::Home);
        assert_eq!(click(Tile::Play), (PLAY, Some(Order::Start(0))));
        let join = click(Tile::Online(Entrance::Join)).0;
        assert!(matches!(join, Front::Code(_)));
    }

    #[test]
    fn a_shortcut_that_cannot_be_used_is_heard() {
        for act in [Act::Create, Act::Join] {
            let mut front = PLAY;
            let reply = front.act(act, around(Room::Stranded));
            assert_eq!((front, reply), (PLAY, Reply::heard(Touch::Refused)));
        }
    }

    #[test]
    fn races_are_watched_and_kept_from_their_page() {
        use Way::{Down, Left, Right, Up};
        let races = Front::Races;
        let act = |mut front: Front, act, count| {
            let around = Around {
                races: count,
                ..around(Room::Home)
            };
            let order = front.act(act, around).order;
            (front, order)
        };
        assert_eq!(act(RACES, Act::Press, 0), (races(0), None));
        for one in [Act::Press, Act::Page, Act::Move(Right), Act::Move(Up)] {
            assert_eq!(act(races(0), one, 0), (races(0), None), "{one:?}");
        }
        for (from, way, to) in [
            (0, Right, 1),
            (0, Down, 3),
            (4, Up, 1),
            (5, Right, 6),
            (6, Left, 5),
            (6, Down, 6),
            (7, Right, 7),
        ] {
            assert_eq!(act(races(from), Act::Move(way), 8).0, races(to));
        }
        let turn = |at, way| act(races(at), Act::Click(Goal::Leaf(way)), 8).0;
        assert_eq!([turn(4, Right), turn(7, Left)], [races(6), races(0)]);
        for (one, order) in [
            (Act::Press, Order::Watch(2)),
            (Act::Page, Order::Keep(2)),
            (Act::Erase, Order::Keep(2)),
        ] {
            assert_eq!(act(races(2), one, 8), (races(2), Some(order)));
        }
        let click = |goal| act(races(2), Act::Click(goal), 8);
        assert_eq!(click(Goal::Race(4)), (races(4), Some(Order::Watch(4))));
        assert_eq!(click(Goal::Keep(4)), (races(4), Some(Order::Keep(4))));
        assert_eq!(act(races(2), Act::Point(Goal::Keep(4)), 8).0, races(4));
        assert_eq!(act(races(2), Act::Back, 8), (RACES, None));
    }

    #[test]
    fn karts_change_on_their_tile_only() {
        let karts = |front, room| after(front, &[Act::Karts(1)], room).1;
        assert_eq!(karts(PLAY, Room::Home), Some(Order::Karts(1)));
        assert_eq!(karts(PLAY, Room::Guest), None);
        assert_eq!(karts(GARAGE, Room::Home), None);
        assert_eq!(karts(CREATE, Room::Home), None);
        let click = Act::Click(Goal::Karts(-1));
        let clicked = after(SETTINGS, &[click], Room::Home);
        assert_eq!(clicked, (PLAY, Some(Order::Karts(-1))));
    }

    #[test]
    fn the_code_of_a_room_is_copied_without_leaving_it() {
        let click = [Act::Click(Goal::Code)];
        for room in [Room::Member, Room::Guest] {
            assert_eq!(after(PLAY, &click, room), (CREATE, Some(Order::CopyCode)));
        }
        assert_eq!(after(PLAY, &click, Room::Home), (PLAY, None));
        let point = [Act::Point(Goal::Code)];
        assert_eq!(after(PLAY, &point, Room::Member), (CREATE, None));
        assert_eq!(after(CREATE, &point, Room::Member), (CREATE, None));
    }

    #[test]
    fn a_code_enters_with_its_last_letter() {
        let write = |text: &str| text.chars().map(Act::Write).collect::<Vec<_>>();
        let start = Front::Code(Draft::default());
        let (front, order) = after(start.clone(), &write("k7qd-m2x"), Room::Home);
        assert!(matches!(&front, Front::Code(draft) if draft.letters == "K7QDM2X"));
        assert_eq!(order, None);
        let (front, order) = after(front, &write("u?é"), Room::Home);
        assert!(matches!(&front, Front::Code(draft) if draft.letters.len() == 7));
        assert_eq!(order, None);
        let (front, order) = after(front, &write("v"), Room::Home);
        assert_eq!(front, PLAY);
        assert_eq!(order, "K7QD-M2XV".parse().ok().map(Order::Enter));

        let half_typed = after(start.clone(), &write("k7q"), Room::Home).0;
        let code = "K7QD-M2XV".parse().unwrap();
        let entered = after(half_typed, &[Act::Enter(code)], Room::Home);
        assert_eq!(entered, (PLAY, Some(Order::Enter(code))));

        // The grid, letter by letter, then one too many erased.
        let acts = [
            Act::Move(Way::Up),
            Act::Move(Way::Left),
            Act::Press,
            Act::Move(Way::Right),
            Act::Click(Goal::Letter(9)),
            Act::Erase,
            Act::Erase,
            Act::Erase,
        ];
        let letters = [0, 0, 1, 1, 2, 1, 0, 0];
        for (done, letters) in letters.into_iter().enumerate() {
            let (front, _) = after(start.clone(), &acts[..=done], Room::Home);
            assert!(matches!(&front, Front::Code(draft) if draft.letters.len() == letters));
        }
        let (front, _) = after(start.clone(), &acts[..3], Room::Home);
        assert!(matches!(&front, Front::Code(draft) if draft.letters == "Q" && draft.at == 23));
        assert_eq!(after(start, &[Act::Back], Room::Home).0, JOIN);
    }

    #[test]
    fn a_dash_is_silent_and_the_mouse_chooses_a_letter_once() {
        let mut front = Front::Code(Draft::default());
        let mut act = |act| front.act(act, around(Room::Home));
        assert_eq!(act(Act::Write('-')), Reply::NOTHING);
        assert_eq!(act(Act::Write('?')), Reply::heard(Touch::Refused));
        let point = Act::Point(Goal::Letter(9));
        assert_eq!(act(point), Reply::heard(Touch::Move));
        assert_eq!(act(point), Reply::NOTHING);
        assert!(front.is_on(Goal::Letter(9)));
    }

    #[test]
    fn leaving_the_game_takes_a_new_press_held_for_long() {
        let at = |ms| Around {
            now: Duration::from_millis(ms),
            ..around(Room::Home)
        };
        let mut front = CREATE;
        front.act(Act::Back, at(0));
        front.act(Act::LetGo, at(2000));
        assert!(front.is_on(Goal::Stay), "the first press never counts");
        front.act(Act::Back, at(3000));
        assert!(front.is_on(Goal::Leave) && !front.is_on(Goal::Stay));
        assert_eq!(front.held(Duration::from_millis(3600)), Some(0.6));
        assert_eq!(front.wait(Duration::from_millis(3999)), None);
        let mut kept = front.clone();
        assert_eq!(kept.act(Act::Press, at(3500)), Reply::NOTHING);
        assert_eq!(kept, front);
        assert_eq!(front.wait(Duration::from_millis(4000)), Some(Order::Quit));
        front.act(Act::LetGo, at(3500));
        assert_eq!(front, CREATE);

        let quit = |acts: &[Act]| after(PLAY, acts, Room::Home);
        let right = Act::Move(Way::Right);
        assert_eq!(quit(&[Act::Back, right, Act::Press]).1, Some(Order::Quit));
        assert_eq!(
            quit(&[Act::Back, Act::Click(Goal::Leave)]).1,
            Some(Order::Quit)
        );
        for stay in [Act::Move(Way::Left), Act::Point(Goal::Stay)] {
            let stays = quit(&[Act::Back, right, stay, Act::Press]);
            assert_eq!(stays, (PLAY, None));
        }
        assert_eq!(quit(&[Act::Back, Act::Press]), (PLAY, None));
        assert_eq!(quit(&[Act::Back, Act::Click(Goal::Back)]), (PLAY, None));
    }

    #[test]
    fn settings_are_changed_and_closed() {
        let row = Page::Sound.first();
        let sound = Front::Settings(row);
        let on = |acts: &[Act]| after(Front::Settings(Page::Game.first()), acts, Room::Home);
        assert_eq!(on(&[Act::Page]), (sound.clone(), None));
        assert_eq!(
            on(&[Act::Page, Act::Page]).0,
            Front::Settings(Page::Game.first())
        );
        assert_eq!(on(&[Act::Click(Goal::Page(Page::Sound))]).0, sound);
        let turn = |by| Some(Order::Turn(row, by));
        for (act, by) in [
            (Act::Move(Way::Left), -1),
            (Act::Move(Way::Right), 1),
            (Act::Press, 1),
            (Act::Click(Goal::Row(row)), 1),
        ] {
            assert_eq!(after(sound.clone(), &[act], Room::Home).1, turn(by));
        }
        let volume = Act::Click(Goal::Row(Row::Volume));
        assert_eq!(on(&[volume]), (Front::Settings(Row::Volume), None));
        for close in [Act::Back, Act::Settings, Act::Click(Goal::Back)] {
            assert_eq!(on(&[close]).0, SETTINGS);
        }
    }

    #[test]
    fn rows_are_chosen_by_the_arrows_and_the_mouse() {
        let [first, second] = [0, 1].map(|n| Page::Game.rows()[n]);
        let mut front = Front::Settings(first);
        let moved = Reply::heard(Touch::Move);
        for (act, row, reply) in [
            (Act::Move(Way::Down), second, moved),
            (Act::Move(Way::Up), first, moved),
            (Act::Point(Goal::Row(second)), second, moved),
            (Act::Point(Goal::Row(second)), second, Reply::NOTHING),
        ] {
            assert_eq!(front.act(act, around(Room::Home)), reply, "{act:?}");
            assert_eq!(front, Front::Settings(row));
        }
    }

    #[test]
    fn a_shortcut_does_what_its_tile_does() {
        use Room::{Guest, Home, Stranded};
        assert_eq!(
            after(SETTINGS, &[Act::Create], Home),
            (PLAY, Some(Order::Create))
        );
        assert_eq!(after(PLAY, &[Act::Create], Guest).1, None);
        for (room, opens) in [(Home, true), (Guest, true), (Stranded, false)] {
            let (front, _) = after(PLAY, &[Act::Join], room);
            assert_eq!(matches!(front, Front::Code(_)), opens);
        }
        let (front, _) = after(PLAY, &[Act::Settings], Home);
        assert_eq!(front, Front::Settings(Page::Game.first()));
    }

    fn cups(cups: usize, steps: Steps) -> Around {
        Around {
            offered: Offered { steps, cups, ..ONE },
            ..around(Room::Home)
        }
    }

    fn on(card: Card) -> Front {
        Front::Choosing(card)
    }

    /// Where each act leads, and what the last one asks.
    fn walk(mut front: Front, acts: &[Act], around: Around) -> (Vec<Front>, Option<Order>) {
        let mut order = None;
        let fronts = acts.iter().map(|act| {
            order = front.act(*act, around).order;
            front.clone()
        });
        (fronts.collect(), order)
    }

    #[test]
    fn arrows_go_from_card_to_card_and_from_leaf_to_leaf() {
        use Way::{Down, Left, Right, Up};
        let moved = |count, columns, from, way| {
            let mut around = cups(count, Steps::Skipped);
            around.columns = columns;
            let front = on(Card::Cup(from));
            match walk(front, &[Act::Move(way)], around).0.remove(0) {
                Front::Choosing(card) => card.at(),
                front => panic!("{front:?}"),
            }
        };
        for (count, columns, from, way, to) in [
            (2, Columns::Two, 0, Right, 1),
            (2, Columns::Two, 0, Down, 0),
            (2, Columns::Two, 1, Right, 1),
            (2, Columns::One, 0, Down, 1),
            (4, Columns::Two, 0, Down, 2),
            (4, Columns::Two, 3, Up, 1),
            (4, Columns::One, 1, Down, 3),
            (6, Columns::Two, 1, Down, 4),
            (6, Columns::Two, 0, Left, 0),
            (7, Columns::Two, 5, Right, 6),
            (7, Columns::Two, 6, Left, 5),
            (7, Columns::Two, 4, Down, 4),
            (7, Columns::Two, 6, Up, 6),
            (10, Columns::Two, 6, Down, 8),
        ] {
            let what = format!("{count} cards, {columns:?}, {from} {way:?}");
            assert_eq!(moved(count, columns, from, way), to, "{what}");
        }
    }

    #[test]
    fn leaves_are_turned_with_a_key_or_the_mouse() {
        let around = cups(14, Steps::Skipped);
        let turned = |from, act| {
            let front = on(Card::Cup(from));
            walk(front, &[act], around).0.remove(0)
        };
        let at = |at| on(Card::Cup(at));
        assert_eq!(turned(4, Act::Page), at(6));
        assert_eq!(turned(13, Act::Page), at(0));
        let click = |way| Act::Click(Goal::Leaf(way));
        assert_eq!(turned(8, click(Way::Right)), at(12));
        assert_eq!(turned(8, click(Way::Left)), at(0));
        assert_eq!(turned(3, click(Way::Left)), at(3));
        let few = cups(4, Steps::Skipped);
        assert_eq!(walk(at(2), &[Act::Page], few).0, [at(2)]);
    }

    #[test]
    fn a_leaf_says_what_it_holds_and_what_is_beside_it() {
        for (leaf, cards, seen, sides) in [
            (0, 1, 0..1, None),
            (0, 6, 0..6, None),
            (0, 7, 0..6, Some([false, true])),
            (1, 7, 6..7, Some([true, false])),
            (1, 14, 6..12, Some([true, true])),
            (2, 14, 12..14, Some([true, false])),
        ] {
            assert_eq!(
                opened(leaf, cards, LEAF),
                (seen, sides),
                "{leaf} of {cards}"
            );
        }
    }

    #[test]
    fn the_band_is_aimed_at_by_arrows_and_the_mouse() {
        use Way::{Left, Right};
        let aimed = |cup: usize, way| {
            let around = Around {
                offered: Offered {
                    cup,
                    cups: 3,
                    ..ONE
                },
                ..around(Room::Home)
            };
            let mut front = PLAY;
            let order = front.act(Act::Move(way), around).order;
            (front, order)
        };
        assert_eq!(aimed(0, Right), (PLAY, Some(Order::Aim(1))));
        assert_eq!(aimed(1, Left), (PLAY, Some(Order::Aim(0))));
        assert_eq!(aimed(0, Left), (PLAY, None));
        let pointed = walk(PLAY, &[Act::Point(Goal::Cup(2))], cups(3, Steps::Skipped));
        assert_eq!(pointed, (vec![PLAY], Some(Order::Aim(2))));
    }

    #[test]
    fn a_press_on_the_band_starts_the_race_it_is_on() {
        let three = cups(3, Steps::Skipped);
        assert_eq!(walk(PLAY, &[Act::Press], three).1, Some(Order::Start(0)));
        let (front, order) = walk(PLAY, &[Act::Click(Goal::Cup(2))], three);
        assert_eq!((front, order), (vec![PLAY], Some(Order::Start(2))));
        let reply = PLAY.clone().act(Act::Click(Goal::Cup(2)), three);
        assert_eq!(reply.touch, Some(Touch::Start));
    }

    #[test]
    fn who_does_not_vote_is_ready_after_the_last_track() {
        let voting = Around {
            votes: true,
            ..cups(3, Steps::Skipped)
        };
        let last = Around {
            offered: Offered {
                cup: 2,
                ..voting.offered
            },
            ..voting
        };
        assert_eq!(walk(PLAY, &[Act::Move(Way::Right)], last).0, [READY]);
        assert_eq!(
            walk(READY, &[Act::Press], last),
            (vec![READY], Some(Order::Abstain))
        );
        assert_eq!(walk(READY, &[Act::Move(Way::Left)], last).0, [PLAY]);
        let alone = Around {
            votes: false,
            ..last
        };
        assert_eq!(walk(PLAY, &[Act::Move(Way::Right)], alone).0, [CREATE]);
    }

    #[test]
    fn whoever_makes_the_game_sees_every_step() {
        use Act::{Back, Press};
        let all = cups(1, Steps::All);
        let [mode, cup] = [Card::Mode(0), Card::Cup(0)].map(on);
        let started = walk(PLAY, &[Press; 3], all);
        assert_eq!(
            started,
            (vec![mode.clone(), cup.clone(), PLAY], Some(Order::Start(0)))
        );
        let back = walk(PLAY, &[Press, Press, Back, Back], all).0;
        assert_eq!(back, [mode.clone(), cup, mode, PLAY]);
    }
}
