//! What the menu shows, and what each press changes. Knows neither the devices nor the room.

use std::time::Duration;

use bevy::prelude::Resource;
use protocol::invitation::RoomCode;
use sound::Touch;

use crate::menu::Page;
use crate::settings::Row;

/// How long the key that asked to leave is held before the game closes.
pub(crate) const HOLD: Duration = Duration::from_secs(1);
/// Letters in a line of the grid that a gamepad chooses from.
pub(crate) const LINE: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Resource)]
pub enum Front {
    Tiles(Tile),
    Settings(Row),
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
    /// Once in a room, both halves are one tile that leaves it.
    Online(Entrance),
    Settings,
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
    /// On the server, and this station decides.
    Host,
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

#[derive(Clone, Copy, Debug)]
pub(crate) struct Around {
    pub(crate) room: Room,
    pub(crate) columns: Columns,
    pub(crate) now: Duration,
}

/// What the mouse can be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Goal {
    Tile(Tile),
    Karts(isize),
    Row(Row),
    Page(Page),
    Stay,
    Leave,
    /// Of the grid of letters.
    Letter(usize),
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
    Karts(isize),
    Page,
    Create,
    Join,
    Settings,
    Write(char),
    Erase,
    Point(Goal),
    Click(Goal),
}

/// What the rest of the game has to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    Start,
    Karts(isize),
    Turn(Row, i8),
    Create,
    Enter(RoomCode),
    LeaveRoom,
    Quit,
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
    fn beside(self, way: Way, around: Around) -> Option<Self> {
        use Entrance::{Create, Join};
        use Way::{Down, Left, Right, Up};
        let has_halves = matches!(around.room, Room::Home | Room::Stranded);
        match (self, way) {
            (Self::Online(Create), Right) if has_halves => return Some(Self::Online(Join)),
            (Self::Online(Join), Left) if has_halves => return Some(Self::Online(Create)),
            _ => {}
        }
        match (around.columns, self, way) {
            (Columns::Two, Self::Play, Right) | (Columns::One, Self::Play, Down) => {
                Some(Self::Online(Create))
            }
            (Columns::Two, Self::Online(_) | Self::Settings, Left)
            | (Columns::One, Self::Online(_), Up) => Some(Self::Play),
            (_, Self::Online(_), Down) => Some(Self::Settings),
            (_, Self::Settings, Up) => Some(Self::Online(Create)),
            _ => None,
        }
    }
}

impl Front {
    pub(crate) fn act(&mut self, act: Act, around: Around) -> Reply {
        if act == Act::Start {
            return self.start(around);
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
            } => Some((now.saturating_sub(*since).as_secs_f32() / HOLD.as_secs_f32()).min(1.0)),
            _ => None,
        }
    }

    /// Whether this is the one that a press would act on.
    pub(crate) fn is_on(&self, goal: Goal) -> bool {
        match (self, goal) {
            (Self::Tiles(on), Goal::Tile(tile)) => *on == tile,
            (Self::Settings(on), Goal::Row(row)) => *on == row,
            (Self::Settings(on), Goal::Page(page)) => Page::of(*on) == page,
            (Self::Code(draft), Goal::Letter(at)) => draft.at == at,
            (Self::Leaving { answer, .. }, Goal::Stay) => *answer == Answer::Stay,
            (Self::Leaving { answer, .. }, Goal::Leave) => *answer != Answer::Stay,
            _ => false,
        }
    }

    fn start(&mut self, around: Around) -> Reply {
        if around.room == Room::Guest {
            return Reply::heard(Touch::Refused);
        }
        *self = Self::Tiles(Tile::Play);
        Reply::ask(Order::Start, Touch::Start)
    }

    fn go(&mut self, front: Self, touch: Touch) -> Reply {
        *self = front;
        Reply::heard(touch)
    }

    fn on_tiles(&mut self, tile: Tile, act: Act, around: Around) -> Reply {
        match act {
            Act::Move(way) => match tile.beside(way, around) {
                Some(tile) => self.go(Self::Tiles(tile), Touch::Move),
                None => Reply::NOTHING,
            },
            Act::Point(Goal::Tile(other)) if other != tile => {
                self.go(Self::Tiles(other), Touch::Move)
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
            Act::Karts(more) if tile == Tile::Play => resize(more, around),
            Act::Create if around.room == Room::Home => {
                self.press(Tile::Online(Entrance::Create), around)
            }
            Act::Join if around.room != Room::Stranded => {
                self.go(Self::Code(Draft::default()), Touch::Press)
            }
            Act::Create | Act::Join => Reply::heard(Touch::Refused),
            Act::Settings => self.go(Self::Settings(Page::Game.first()), Touch::Press),
            Act::Back | Act::Click(Goal::Back) => {
                let answer = Answer::Stay;
                self.go(Self::Leaving { from: tile, answer }, Touch::Back)
            }
            _ => Reply::NOTHING,
        }
    }

    fn press(&mut self, tile: Tile, around: Around) -> Reply {
        match (tile, around.room) {
            (Tile::Play, _) => self.start(around),
            (Tile::Settings, _) => self.go(Self::Settings(Page::Game.first()), Touch::Press),
            (Tile::Online(_), Room::Stranded) => Reply::heard(Touch::Refused),
            (Tile::Online(Entrance::Create), Room::Home) => {
                *self = Self::Tiles(Tile::Play);
                Reply::ask(Order::Create, Touch::Press)
            }
            (Tile::Online(Entrance::Join), Room::Home) => {
                self.go(Self::Code(Draft::default()), Touch::Press)
            }
            (Tile::Online(_), Room::Host | Room::Guest | Room::Refused) => {
                Reply::ask(Order::LeaveRoom, Touch::Back)
            }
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
                    Ok(code) => {
                        *self = Self::Tiles(Tile::Play);
                        Reply::ask(Order::Enter(code), Touch::Press)
                    }
                    Err(_) => Reply::heard(Touch::Press),
                }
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
    const SETTINGS: Front = Front::Tiles(Tile::Settings);

    fn around(room: Room) -> Around {
        Around {
            room,
            columns: Columns::Two,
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
            (Front::Settings(Row::Language), goals[2]),
            (Front::Settings(Row::Volume), goals[3]),
            (draft(0), goals[4]),
            (draft(3), goals[5]),
            (leaving(Answer::Stay), goals[6]),
            (leaving(held), goals[7]),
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
    fn arrows_reach_every_tile_in_both_shapes() {
        use Way::{Down, Left, Right, Up};
        let wide = [
            (PLAY, Right, CREATE),
            (CREATE, Right, JOIN),
            (JOIN, Left, CREATE),
            (CREATE, Left, PLAY),
            (CREATE, Down, SETTINGS),
            (JOIN, Down, SETTINGS),
            (SETTINGS, Up, CREATE),
            (SETTINGS, Left, PLAY),
            (PLAY, Down, PLAY),
            (SETTINGS, Right, SETTINGS),
        ];
        let narrow = [
            (PLAY, Down, CREATE),
            (CREATE, Right, JOIN),
            (JOIN, Left, CREATE),
            (CREATE, Up, PLAY),
            (JOIN, Down, SETTINGS),
            (SETTINGS, Up, CREATE),
            (PLAY, Right, PLAY),
            (CREATE, Left, CREATE),
        ];
        for (columns, moves) in [(Columns::Two, &wide[..]), (Columns::One, &narrow[..])] {
            for (from, way, to) in moves {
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
        let (front, _) = after(CREATE, &[Act::Move(Right)], Room::Host);
        assert_eq!(front, CREATE, "a room is one tile");
        assert_eq!(after(JOIN, &[Act::Move(Left)], Room::Host).0, PLAY);
    }

    #[test]
    fn each_tile_does_what_it_says() {
        use Room::{Guest, Home, Host, Stranded};
        let press = |front, room| after(front, &[Act::Press], room);
        for room in [Home, Host, Stranded] {
            assert_eq!(press(PLAY, room), (PLAY, Some(Order::Start)));
        }
        assert_eq!(press(PLAY, Guest), (PLAY, None));
        assert_eq!(press(CREATE, Home), (PLAY, Some(Order::Create)));
        assert_eq!(press(JOIN, Home), (Front::Code(Draft::default()), None));
        for front in [CREATE, JOIN] {
            assert_eq!(press(front.clone(), Stranded), (front.clone(), None));
            for room in [Host, Guest] {
                let left = (front.clone(), Some(Order::LeaveRoom));
                assert_eq!(press(front.clone(), room), left);
            }
        }
        let page = Front::Settings(Page::Game.first());
        assert_eq!(press(SETTINGS, Guest), (page.clone(), None));
        let start = |front| after(front, &[Act::Start], Home);
        for front in [SETTINGS, page, Front::Code(Draft::default())] {
            assert_eq!(start(front), (PLAY, Some(Order::Start)));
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
        assert_eq!(click(Tile::Play), (PLAY, Some(Order::Start)));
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
    fn karts_change_on_their_tile_only() {
        let karts = |front, room| after(front, &[Act::Karts(1)], room).1;
        assert_eq!(karts(PLAY, Room::Home), Some(Order::Karts(1)));
        assert_eq!(karts(PLAY, Room::Guest), None);
        assert_eq!(karts(CREATE, Room::Home), None);
        let click = Act::Click(Goal::Karts(-1));
        let clicked = after(SETTINGS, &[click], Room::Home);
        assert_eq!(clicked, (PLAY, Some(Order::Karts(-1))));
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
}
