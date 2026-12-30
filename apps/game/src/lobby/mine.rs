//! The tracks of the players: the list, what a new one starts from, and what can be done with one.

use bevy::prelude::*;
use bevy::text::LineBreak;
use sound::Touch;

use super::front::{Act, Around, Front, Goal, LEAF, Order, Reply, Room, Tile, Way};
use super::front::{beside, opened, turned};
use super::hands::Target;
use super::steps::{Look, cards, share};
use super::tiles::Leans;
use super::{Format, Station, Touched, shown};
use crate::cardboard::{Drawing, Kit, Marked, Workbench};
use crate::choice::Offer;
use crate::players::Controller;
use crate::table::Table;
use crate::texts::{Language, LobbyTexts};
use crate::tracks::{LETTERS, Reading, STARTER, Shelf, TrackName, Tracks};

/// What is seen of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mine {
    /// The card that makes a track comes first, then each track.
    List(usize),
    /// What a new one starts from: a small loop, or a track of the game.
    Start(usize),
    One {
        at: usize,
        deed: Deed,
    },
    /// A name is being typed.
    Naming {
        at: usize,
        name: String,
    },
    Deleting {
        at: usize,
        answer: Doubt,
    },
}

/// What can be done with a track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Deed {
    #[default]
    Race,
    Rename,
    Copy,
    Delete,
}

/// To the question that comes before a track is deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doubt {
    Keep,
    Delete,
}

/// What the mouse can be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    Track(usize),
    Start(usize),
    Deed(Deed),
    Doubt(Doubt),
}

/// What is done on the disk, or with the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// The list is read again.
    Open,
    Create {
        from: usize,
    },
    Race(usize),
    /// The front holds the name.
    Rename(usize),
    Copy(usize),
    Delete(usize),
}

/// How many cards the list and the starts have.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Counts {
    pub(crate) tracks: usize,
    pub(crate) starts: usize,
}

impl Counts {
    pub(super) fn of(shelf: &Shelf, offer: &Offer) -> Self {
        Self {
            tracks: shelf.tracks().len(),
            starts: offer.cups().flat_map(|cup| cup.tracks()).count(),
        }
    }
}

impl Deed {
    pub(crate) const ALL: [Self; 4] = [Self::Race, Self::Rename, Self::Copy, Self::Delete];
}

impl Mine {
    /// Whether the keyboard writes a name.
    pub(crate) fn is_typing(&self) -> bool {
        matches!(self, Self::Naming { .. })
    }

    /// The track that could be raced next.
    pub(super) fn looked_at(&self) -> Option<usize> {
        match self {
            Self::One { at, .. } => Some(*at),
            _ => None,
        }
    }

    pub(super) fn is_on(&self, spot: Spot) -> bool {
        match (self, spot) {
            (Self::List(on), Spot::Track(at)) | (Self::Start(on), Spot::Start(at)) => *on == at,
            (Self::One { deed, .. }, Spot::Deed(other)) => *deed == other,
            (Self::Deleting { answer, .. }, Spot::Doubt(other)) => *answer == other,
            _ => false,
        }
    }

    pub(super) fn act(&self, act: Act, around: Around) -> (Front, Reply) {
        let (next, reply) = match self {
            Self::List(at) => list(*at, act, around),
            Self::Start(at) => start(*at, act, around),
            Self::One { at, deed } => one(*at, *deed, act, around),
            Self::Naming { at, name } => naming(*at, name, act),
            Self::Deleting { at, answer } => deleting(*at, *answer, act),
        };
        (next.unwrap_or_else(|| Front::Mine(self.clone())), reply)
    }
}

type Next = (Option<Front>, Reply);

fn go(mine: Mine, touch: Touch) -> Next {
    (Some(Front::Mine(mine)), Reply::heard(touch))
}

fn ask(change: Change, touch: Touch) -> Next {
    (None, Reply::ask(Order::Mine(change), touch))
}

/// Another card among as many, with the keys or the mouse.
fn browse(
    at: usize,
    count: usize,
    act: Act,
    around: Around,
    pointed: Option<usize>,
) -> Option<usize> {
    match act {
        Act::Move(way) => beside(at, count, way, around.columns),
        Act::Click(Goal::Leaf(way)) => turned(at, count, way),
        Act::Page => turned(at, count, Way::Right)
            .or(Some(0))
            .filter(|_| count > LEAF),
        Act::Point(_) => pointed.filter(|other| *other != at),
        _ => None,
    }
}

fn list(at: usize, act: Act, around: Around) -> Next {
    let open = |at: usize| match at.checked_sub(1) {
        None => go(Mine::Start(0), Touch::Press),
        Some(at) if at < around.mine.tracks => {
            let deed = Deed::default();
            go(Mine::One { at, deed }, Touch::Press)
        }
        Some(_) => (None, Reply::NOTHING),
    };
    let pointed = match act {
        Act::Press => return open(at),
        Act::Click(Goal::Mine(Spot::Track(at))) => return open(at),
        Act::Back | Act::Click(Goal::Back) => {
            return (Some(Front::Tiles(Tile::Tracks)), Reply::heard(Touch::Back));
        }
        Act::Point(Goal::Mine(Spot::Track(other))) => Some(other),
        _ => None,
    };
    match browse(at, around.mine.tracks + 1, act, around, pointed) {
        Some(at) => go(Mine::List(at), Touch::Move),
        None => (None, Reply::NOTHING),
    }
}

fn start(at: usize, act: Act, around: Around) -> Next {
    let pointed = match act {
        Act::Press => return ask(Change::Create { from: at }, Touch::Press),
        Act::Click(Goal::Mine(Spot::Start(from))) => {
            return ask(Change::Create { from }, Touch::Press);
        }
        Act::Back | Act::Click(Goal::Back) => return go(Mine::List(0), Touch::Back),
        Act::Point(Goal::Mine(Spot::Start(other))) => Some(other),
        _ => None,
    };
    match browse(at, around.mine.starts + 1, act, around, pointed) {
        Some(at) => go(Mine::Start(at), Touch::Move),
        None => (None, Reply::NOTHING),
    }
}

fn one(at: usize, deed: Deed, act: Act, around: Around) -> Next {
    let press = |deed| match deed {
        Deed::Race if matches!(around.room, Room::Member | Room::Guest) => {
            (None, Reply::heard(Touch::Refused))
        }
        Deed::Race => ask(Change::Race(at), Touch::Start),
        Deed::Rename => ask(Change::Rename(at), Touch::Press),
        Deed::Copy => ask(Change::Copy(at), Touch::Press),
        Deed::Delete => {
            let answer = Doubt::Keep;
            go(Mine::Deleting { at, answer }, Touch::Press)
        }
    };
    let pointed = match act {
        Act::Press => return press(deed),
        Act::Click(Goal::Mine(Spot::Deed(deed))) => return press(deed),
        Act::Back | Act::Click(Goal::Back) => return go(Mine::List(at + 1), Touch::Back),
        Act::Point(Goal::Mine(Spot::Deed(other))) => Some(other as usize),
        _ => None,
    };
    match browse(deed as usize, Deed::ALL.len(), act, around, pointed) {
        Some(next) => {
            let deed = Deed::ALL[next];
            go(Mine::One { at, deed }, Touch::Move)
        }
        None => (None, Reply::NOTHING),
    }
}

fn naming(at: usize, name: &str, act: Act) -> Next {
    let typed = |name: String, touch| go(Mine::Naming { at, name }, touch);
    match act {
        Act::Write(letter) if !letter.is_control() && name.chars().count() < LETTERS => {
            typed(format!("{name}{letter}"), Touch::Press)
        }
        Act::Write(_) => (None, Reply::heard(Touch::Refused)),
        Act::Erase => {
            let mut name = name.to_owned();
            match name.pop() {
                Some(_) => typed(name, Touch::Back),
                None => (None, Reply::heard(Touch::Refused)),
            }
        }
        Act::Press => ask(Change::Rename(at), Touch::Press),
        Act::Back | Act::Click(Goal::Back) => {
            let deed = Deed::Rename;
            go(Mine::One { at, deed }, Touch::Back)
        }
        _ => (None, Reply::NOTHING),
    }
}

fn deleting(at: usize, answer: Doubt, act: Act) -> Next {
    let press = |answer| match answer {
        Doubt::Delete => ask(Change::Delete(at), Touch::Back),
        Doubt::Keep => {
            let deed = Deed::Delete;
            go(Mine::One { at, deed }, Touch::Back)
        }
    };
    let next = match act {
        Act::Press => return press(answer),
        Act::Click(Goal::Mine(Spot::Doubt(answer))) => return press(answer),
        Act::Back | Act::Click(Goal::Back) => return press(Doubt::Keep),
        Act::Move(Way::Left | Way::Up) => Doubt::Keep,
        Act::Move(Way::Right | Way::Down) => Doubt::Delete,
        Act::Point(Goal::Mine(Spot::Doubt(other))) => other,
        _ => return (None, Reply::NOTHING),
    };
    if next == answer {
        return (None, Reply::NOTHING);
    }
    let answer = next;
    go(Mine::Deleting { at, answer }, Touch::Move)
}

impl Station<'_, '_> {
    /// Does it, then shows where it leads. Nothing changes when the disk refuses.
    pub(super) fn arrange(&mut self, change: Change, front: &mut Front, by: Controller) {
        let Some(tracks) = self.tracks.as_deref().cloned() else {
            self.touched.write(Touched(Touch::Refused));
            return;
        };
        match self.changed(&tracks, change, front, by) {
            Ok(Some(mine)) => *front = Front::Mine(mine),
            Ok(None) => {
                self.touched.write(Touched(Touch::Refused));
            }
            Err(e) => {
                error!("the tracks of the player cannot be changed: {e}");
                self.touched.write(Touched(Touch::Refused));
            }
        }
    }

    /// What to show next. None when it cannot be done.
    fn changed(
        &mut self,
        tracks: &Tracks,
        change: Change,
        front: &Front,
        by: Controller,
    ) -> std::io::Result<Option<Mine>> {
        let on = |at, deed| Some(Mine::One { at, deed });
        let all = self.shelf.tracks();
        let next = match change {
            Change::Open => {
                self.shelf.fill(tracks)?;
                Some(Mine::List(0))
            }
            Change::Create { from } => {
                let language = self.settings.language();
                let mut starts = self.offer.cups().flat_map(|cup| cup.tracks());
                let (name, source) = match from.checked_sub(1) {
                    None => (language.texts().lobby.my_track, STARTER),
                    Some(at) => match starts.nth(at) {
                        Some(track) => (language.of(&track.name), track.source.as_str()),
                        None => return Ok(None),
                    },
                };
                let Ok(name) = TrackName::try_from(name.to_owned()) else {
                    return Ok(None);
                };
                let own = tracks.add(name.unlike(all), source)?;
                self.shelf.fill(tracks)?;
                on(self.shelf.place_of(&own), Deed::Race)
            }
            Change::Copy(at) => {
                let Some(copied) = all.get(at) else {
                    return Ok(None);
                };
                let own = tracks.add(copied.own.name.clone().unlike(all), &copied.own.source)?;
                self.shelf.fill(tracks)?;
                on(self.shelf.place_of(&own), Deed::Race)
            }
            Change::Rename(at) => {
                let Some(mut own) = all.get(at).map(|kept| kept.own.clone()) else {
                    return Ok(None);
                };
                let Front::Mine(Mine::Naming { name, .. }) = front else {
                    let name = own.name.to_string();
                    return Ok(Some(Mine::Naming { at, name }));
                };
                let Ok(name) = TrackName::try_from(name.clone()) else {
                    return Ok(None);
                };
                own.rename(name)?;
                self.shelf.fill(tracks)?;
                on(self.shelf.place_of(&own), Deed::Race)
            }
            Change::Delete(at) => {
                let Some(kept) = all.get(at) else {
                    return Ok(None);
                };
                kept.own.clone().delete()?;
                self.shelf.fill(tracks)?;
                Some(Mine::List(at.min(self.shelf.tracks().len())))
            }
            Change::Race(at) => {
                let Some(Reading::Done { road, .. }) = all.get(at).map(|kept| &kept.reading) else {
                    return Ok(None);
                };
                let road = road.clone();
                if self.room() == Room::Refused {
                    self.table.go_home();
                }
                self.players.need_one(by, self.settings.mine);
                self.table.bring(self.players.players());
                self.table.start_own(road);
                self.table.refresh();
                on(at, Deed::Race)
            }
        };
        Ok(next)
    }
}

/// What the page was written for. The rest only moves on it.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub(super) enum Sheet {
    #[default]
    Blank,
    List(usize),
    Start(usize),
    One(usize),
    Naming,
    Deleting(usize),
}

impl Sheet {
    fn of(mine: &Mine) -> Self {
        match mine {
            Mine::List(at) => Self::List(at / LEAF),
            Mine::Start(at) => Self::Start(at / LEAF),
            Mine::One { at, .. } => Self::One(*at),
            Mine::Naming { .. } => Self::Naming,
            Mine::Deleting { at, .. } => Self::Deleting(*at),
        }
    }
}

/// Shows that a race is on its way.
#[derive(Component)]
pub(super) struct Warming;

/// The name as it is typed.
#[derive(Component)]
pub(super) struct Typed;

/// Writes the page again when it shows something else, or when the shelf changed.
pub(super) fn write(
    mut commands: Commands,
    front: Res<Front>,
    (shelf, offer, format): (Res<Shelf>, Res<Offer>, Res<Format>),
    bench: Workbench,
    mut pages: Query<(Entity, &mut Sheet)>,
) {
    let Front::Mine(mine) = &*front else { return };
    let now = Sheet::of(mine);
    for (page, mut sheet) in &mut pages {
        if *sheet == now && !shelf.is_changed() {
            continue;
        }
        *sheet = now;
        let kit = bench.kit();
        let language = bench.settings.language();
        let writer = Writer {
            kit: &kit,
            format: *format,
            shelf: &shelf,
            offer: &offer,
            language,
            texts: &language.texts().lobby,
        };
        commands
            .entity(page)
            .despawn_children()
            .with_children(|place| writer.write(place, now));
    }
}

pub(super) fn tell(
    front: Res<Front>,
    table: Res<Table>,
    mut typed: Query<&mut Text, With<Typed>>,
    mut warming: Query<&mut Visibility, With<Warming>>,
) {
    for mut visibility in &mut warming {
        visibility.set_if_neq(shown(table.race().is_some()));
    }
    if let Front::Mine(Mine::Naming { name, .. }) = &*front {
        for mut text in &mut typed {
            text.set_if_neq(Text(format!("{name}|")));
        }
    }
}

struct Writer<'a> {
    kit: &'a Kit<'a>,
    format: Format,
    shelf: &'a Shelf,
    offer: &'a Offer,
    language: Language,
    texts: &'a LobbyTexts,
}

impl Writer<'_> {
    fn write(&self, place: &mut ChildSpawnerCommands, sheet: Sheet) {
        match sheet {
            Sheet::Blank => {}
            Sheet::List(leaf) => self.list(place, leaf),
            Sheet::Start(leaf) => self.starts(place, leaf),
            Sheet::One(at) => self.one(place, at),
            Sheet::Naming => self.naming(place),
            Sheet::Deleting(at) => self.deleting(place, at),
        }
    }

    /// Some cards of a longer list, under its title.
    fn leaf(
        &self,
        place: &mut ChildSpawnerCommands,
        (title, leaf, count): (&str, usize, usize),
        goal: impl Fn(usize) -> Spot,
        card: impl Fn(&mut ChildSpawnerCommands, &Look, usize),
    ) {
        let kit = self.kit;
        let (seen, sides) = opened(leaf, count);
        let head = Node {
            align_items: AlignItems::Center,
            column_gap: vmin(2),
            ..default()
        };
        place.spawn(head).with_children(|head| {
            head.spawn((kit.text(title, 5.4), TextLayout::no_wrap()));
            if let Some([left, right]) = sides {
                kit.button(head, "‹", Goal::Leaf(Way::Left), shown(left));
                kit.button(head, "›", Goal::Leaf(Way::Right), shown(right));
            }
        });
        let look = Look::of(seen.len(), self.format);
        let goals: Vec<_> = seen.clone().map(|at| Goal::Mine(goal(at))).collect();
        cards(kit, place, self.format, &goals, |inner, at| {
            card(inner, &look, seen.start + at);
        });
    }

    fn list(&self, place: &mut ChildSpawnerCommands, leaf: usize) {
        let tracks = self.shelf.tracks();
        let head = (self.texts.my_tracks, leaf, tracks.len() + 1);
        self.leaf(place, head, Spot::Track, |card, look, at| {
            let kept = at.checked_sub(1).map(|at| &tracks[at]);
            let drawing = kept.and_then(|kept| kept.reading.drawing());
            self.kit.hole(card, share(), drawing, (), |hole| {
                if kept.is_none() {
                    hole.spawn(self.kit.text("+", 9.0));
                }
            });
            let name = kept.map(|kept| kept.own.name.to_string());
            let name = name.as_deref().unwrap_or(self.texts.new_track);
            self.kit.sticker(card, &look.fitted(name), look.title, ());
        });
    }

    fn starts(&self, place: &mut ChildSpawnerCommands, leaf: usize) {
        let tracks: Vec<_> = self.offer.cups().flat_map(|cup| cup.tracks()).collect();
        let head = (self.texts.start_from, leaf, tracks.len() + 1);
        self.leaf(place, head, Spot::Start, |card, look, at| {
            let (name, drawing) = match at.checked_sub(1) {
                None => (self.texts.small_loop, self.shelf.starter().drawing()),
                Some(at) => {
                    let track = tracks[at];
                    let drawing = Drawing::Whole(&track.id);
                    (self.language.of(&track.name), Some(drawing))
                }
            };
            self.kit.hole(card, share(), drawing, (), |_| {});
            self.kit.sticker(card, &look.fitted(name), look.title, ());
        });
    }

    fn one(&self, place: &mut ChildSpawnerCommands, at: usize) {
        let kit = self.kit;
        let Some(kept) = self.shelf.tracks().get(at) else {
            return;
        };
        self.name(place, &kept.own.name);
        let (direction, size) = match self.format {
            Format::Wide => (FlexDirection::Row, 3.6),
            Format::Square => (FlexDirection::Column, 3.4),
            Format::Tall => (FlexDirection::Column, 2.6),
        };
        let both = Node {
            flex_direction: direction,
            column_gap: vmin(3.4),
            row_gap: vmin(3.4),
            ..share()
        };
        let map = Node {
            padding: UiRect::all(vmin(2.4)),
            flex_direction: FlexDirection::Column,
            ..share()
        };
        let actions = Node {
            flex_direction: FlexDirection::Column,
            ..share()
        };
        place.spawn(both).with_children(|both| {
            kit.card(both, map, (), |card| {
                kit.hole(card, share(), kept.reading.drawing(), (), |hole| {
                    let sign = |parts| (parts, kit.text(self.texts.warming_up, 3.0));
                    hole.spawn((sign(Warming), Visibility::Hidden));
                    if matches!(kept.reading, Reading::Failed) {
                        let words = kit.text(self.texts.unready, 2.8);
                        hole.spawn((words, TextLayout::justify(Justify::Center)));
                    }
                });
            });
            both.spawn(actions).with_children(|actions| {
                let goals = Deed::ALL.map(|deed| Goal::Mine(Spot::Deed(deed)));
                cards(kit, actions, self.format, &goals, |card, at| {
                    let middle = Node {
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..share()
                    };
                    let title = (self.texts.deed)(Deed::ALL[at]);
                    card.spawn(middle)
                        .with_children(|middle| kit.sticker(middle, title, size, ()));
                });
            });
        });
    }

    /// A long name takes two lines.
    fn name(&self, place: &mut ChildSpawnerCommands, name: &TrackName) {
        let size = match self.format {
            Format::Wide => 5.4,
            Format::Square => 4.4,
            Format::Tall => 3.2,
        };
        place.spawn((
            self.kit.text(name.to_string(), size),
            TextLayout::new(Justify::Left, LineBreak::WordOrCharacter),
        ));
    }

    fn naming(&self, place: &mut ChildSpawnerCommands) {
        let kit = self.kit;
        place.spawn(kit.text(self.texts.track_name, 5.4));
        let node = Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_direction: FlexDirection::Column,
            row_gap: vmin(3),
            padding: UiRect::all(vmin(4)),
            ..share()
        };
        let size = match self.format {
            Format::Wide => 7.0,
            Format::Square => 5.0,
            Format::Tall => 4.0,
        };
        kit.card(place, node, (), |card| {
            let centred = TextLayout::new(Justify::Center, LineBreak::WordOrCharacter);
            card.spawn((Typed, kit.text("|", size), centred));
            let words = kit.text(self.texts.type_name, 3.0);
            card.spawn((words, TextLayout::justify(Justify::Center)));
        });
    }

    fn deleting(&self, place: &mut ChildSpawnerCommands, at: usize) {
        let kit = self.kit;
        let Some(kept) = self.shelf.tracks().get(at) else {
            return;
        };
        let title = match self.format {
            Format::Wide | Format::Square => 5.4,
            Format::Tall => 4.0,
        };
        place.spawn(kit.text(self.texts.delete_track, title));
        self.name(place, &kept.own.name);
        let size = match self.format {
            Format::Wide => 6.0,
            Format::Square => 4.6,
            Format::Tall => 3.0,
        };
        let row = Node {
            height: vmin(26),
            column_gap: vmin(3.4),
            ..default()
        };
        let node = Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..share()
        };
        place.spawn(row).with_children(|row| {
            for (doubt, title) in [
                (Doubt::Keep, self.texts.keep),
                (Doubt::Delete, (self.texts.deed)(Deed::Delete)),
            ] {
                let goal = Goal::Mine(Spot::Doubt(doubt));
                kit.card(
                    row,
                    node.clone(),
                    (Target(goal), Leans(vec![goal])),
                    |card| {
                        kit.sticker(card, title, size, ());
                        kit.mark(card, &[goal], Marked::Card);
                    },
                );
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::front::{Columns, Offered};
    use super::*;
    use crate::choice::Steps;

    fn around(room: Room) -> Around {
        Around {
            room,
            offered: Offered {
                steps: Steps::OnlyChoices,
                modes: 1,
                cups: 3,
                cup: 0,
            },
            races: 0,
            mine: Counts {
                tracks: 7,
                starts: 3,
            },
            votes: false,
            columns: Columns::Two,
            has_update: false,
            now: Duration::ZERO,
        }
    }

    /// What is seen and what is done after these acts.
    fn after(mine: Mine, acts: &[Act]) -> (Front, Option<Order>) {
        let mut front = Front::Mine(mine);
        let mut order = None;
        for act in acts {
            order = front.act(*act, around(Room::Home)).order;
        }
        (front, order)
    }

    #[test]
    fn a_track_is_found_with_the_keys_and_with_the_mouse() {
        use Act::{Back, Click, Move, Page, Point, Press};
        let one = |at| {
            Front::Mine(Mine::One {
                at,
                deed: Deed::Race,
            })
        };
        let list = |at| Front::Mine(Mine::List(at));
        let track = |at| Goal::Mine(Spot::Track(at));
        let from = |acts: &[Act]| after(Mine::List(0), acts).0;
        assert_eq!(from(&[Press]), Front::Mine(Mine::Start(0)));
        assert_eq!(from(&[Move(Way::Right), Press]), one(0));
        assert_eq!(from(&[Page, Move(Way::Right), Press]), one(6));
        assert_eq!(from(&[Page, Move(Way::Right), Move(Way::Right)]), list(7));
        assert_eq!(from(&[Page, Page]), list(0));
        assert_eq!(from(&[Point(track(3))]), list(3));
        assert_eq!(from(&[Click(track(3))]), one(2));
        assert_eq!(from(&[Click(track(3)), Back]), list(3));
        assert_eq!(from(&[Click(track(9))]), list(0), "it is gone");
        assert_eq!(from(&[Back]), Front::Tiles(Tile::Tracks));
        assert_eq!(from(&[Press, Back]), list(0));
    }

    #[test]
    fn each_deed_asks_for_what_it_says() {
        let asked = |mine, act| after(mine, &[act]).1;
        let deed = |deed| Act::Click(Goal::Mine(Spot::Deed(deed)));
        let one = Mine::One {
            at: 4,
            deed: Deed::Race,
        };
        for (act, change) in [
            (Act::Press, Change::Race(4)),
            (deed(Deed::Rename), Change::Rename(4)),
            (deed(Deed::Copy), Change::Copy(4)),
        ] {
            assert_eq!(asked(one.clone(), act), Some(Order::Mine(change)));
        }
        let from = Some(Order::Mine(Change::Create { from: 2 }));
        assert_eq!(asked(Mine::Start(2), Act::Press), from);

        let (front, order) = after(one.clone(), &[deed(Deed::Delete), Act::Press]);
        let back = Mine::One {
            at: 4,
            deed: Deed::Delete,
        };
        assert_eq!((front, order), (Front::Mine(back), None), "it is kept");
        let sure = [deed(Deed::Delete), Act::Move(Way::Right), Act::Press];
        let deleted = Some(Order::Mine(Change::Delete(4)));
        assert_eq!(after(one, &sure).1, deleted);
    }

    #[test]
    fn a_room_does_not_race_on_the_track_of_a_player() {
        for room in [Room::Member, Room::Guest] {
            let mut front = Front::Mine(Mine::One {
                at: 0,
                deed: Deed::Race,
            });
            let reply = front.act(Act::Press, around(room));
            assert_eq!(reply, Reply::heard(Touch::Refused));
        }
    }

    #[test]
    fn a_name_stops_at_its_longest() {
        let naming = |name: String| Mine::Naming { at: 0, name };
        let letter = [Act::Write('é')];
        let (front, _) = after(naming("a".repeat(LETTERS - 1)), &letter);
        let full = format!("{}é", "a".repeat(LETTERS - 1));
        assert_eq!(front, Front::Mine(naming(full.clone())));
        assert_eq!(after(naming(full.clone()), &letter).0, front);
        let (front, _) = after(naming(full), &[Act::Erase]);
        assert_eq!(front, Front::Mine(naming("a".repeat(LETTERS - 1))));
        assert_eq!(
            after(naming(String::new()), &[Act::Erase]).0,
            Front::Mine(naming(String::new()))
        );
    }
}
