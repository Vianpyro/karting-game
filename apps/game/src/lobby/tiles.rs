//! The first screen: play here, go online, change the settings.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use protocol::invitation::EntryRefusal;
use protocol::room::{RoomView, StageView};
use sim::Governance;

use super::front::{Goal, Room};
use super::hands::Target;
use super::preview::{Pane, Shows};
use super::{Copied, Entrance, Format, Place, Tile, code, offered, shown};
use crate::cardboard::{self, Kit, Lift, Marked, Sticker};
use crate::choice::Offer;
use crate::set::Stage;
use crate::settings::Settings;
use crate::table::{Standing, Table, players};
use crate::texts::{Language, LobbyTexts, Texts, Wait};
use crate::versions::Versions;

const PLAY: Goal = Goal::Tile(Tile::Play);
const RACES: Goal = Goal::Tile(Tile::Races);
const TRACKS: Goal = Goal::Tile(Tile::Tracks);
const CREATE: Goal = Goal::Tile(Tile::Online(Entrance::Create));
const JOIN: Goal = Goal::Tile(Tile::Online(Entrance::Join));

/// A card that leans while one of these is chosen.
#[derive(Component)]
#[require(Lift, UiTransform, ZIndex)]
pub(super) struct Leans(pub(super) Vec<Goal>);

/// What changes on the tiles.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub(super) enum Part {
    /// Has the shape of the window, which it will grow into.
    Opening,
    Title,
    Grid,
    /// The buttons that change the grid.
    Resize,
    /// What the race is, and the button that changes it.
    Choice,
    Warming,
    Halves,
    NoServer,
    /// The room, instead of the halves.
    Room,
    Code,
    Wait,
    Screens,
}

const PADDING: f32 = 2.4;

pub(super) fn spawn(
    kit: &Kit,
    place: &mut ChildSpawnerCommands,
    format: Format,
    offer: &Offer,
    language: Language,
) {
    let (direction, play) = match format {
        Format::Tall => (FlexDirection::Column, 0.82),
        Format::Square => (FlexDirection::Row, 1.12),
        Format::Wide => (FlexDirection::Row, 1.7),
    };
    let share = |grow: f32| Node {
        flex_direction: FlexDirection::Column,
        flex_grow: grow,
        flex_basis: vmin(0),
        min_width: vmin(0),
        min_height: vmin(0),
        ..default()
    };
    let online = match format {
        Format::Tall => 2.5,
        Format::Square | Format::Wide => 1.25,
    };
    let gap = match format {
        Format::Tall => vmin(2.4),
        Format::Square | Format::Wide => vmin(3.4),
    };
    let home = Node {
        flex_direction: direction,
        column_gap: gap,
        row_gap: gap,
        ..cardboard::whole()
    };
    let column = Node {
        row_gap: gap,
        ..share(1.0)
    };
    let padded = |grow| Node {
        padding: UiRect::all(vmin(PADDING)),
        ..share(grow)
    };
    let titled = |card: &mut ChildSpawnerCommands, title: &str, size, parts: Option<Part>| {
        let node = Node {
            position_type: PositionType::Absolute,
            left: vmin(3.4),
            top: vmin(2.6),
            ..default()
        };
        match parts {
            Some(part) => kit.sticker(card, title, size, (node, part)),
            None => kit.sticker(card, title, size, node),
        }
    };
    let texts = &language.texts().lobby;
    place.spawn(home).with_children(|home| {
        kit.card(
            home,
            padded(play),
            (Target(PLAY), Leans(vec![PLAY, RACES, TRACKS])),
            |card| {
                self::play(kit, card, format, texts);
                choice(kit, card, format, offer, language);
                titled(card, texts.play, title_size(format), Some(Part::Title));
                kit.mark(card, &[PLAY], Marked::Card);
            },
        );
        home.spawn(column).with_children(|column| {
            kit.card(column, share(online), Leans(vec![CREATE, JOIN]), |card| {
                let whole = Node {
                    padding: UiRect::all(vmin(PADDING)),
                    column_gap: vmin(1.6),
                    ..cardboard::whole()
                };
                card.spawn((Part::Halves, whole.clone(), Visibility::Hidden))
                    .with_children(|halves| {
                        self::halves(kit, halves, format, [texts.create, texts.join]);
                        self::plate(kit, halves, texts.no_server);
                        titled(halves, texts.online, small_title(format), None);
                    });
                let node = Node {
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceBetween,
                    ..whole
                };
                card.spawn((Part::Room, node, Target(CREATE), Visibility::Hidden))
                    .with_children(|card| {
                        self::away(kit, card, format, texts.room, texts.leave_room);
                        kit.mark(card, &[CREATE, JOIN], Marked::Card);
                    });
            });
            let row = Node {
                flex_direction: FlexDirection::Row,
                column_gap: gap,
                ..share(1.0)
            };
            column.spawn(row).with_children(|row| {
                for (tile, title) in [
                    (Tile::Garage, texts.garage),
                    (Tile::Settings, texts.settings),
                ] {
                    let goal = Goal::Tile(tile);
                    let node = Node {
                        padding: UiRect::all(vmin(1.6)),
                        ..share(1.0)
                    };
                    let parts = (Target(goal), Leans(vec![goal]));
                    kit.card(row, node, parts, |card| {
                        let (size, bottom) = match format {
                            Format::Square => (2.5, 1.4),
                            Format::Tall => (2.9, 0.7),
                            Format::Wide => (3.2, 1.4),
                        };
                        kit.hole(card, share(1.0), None, Shows(Pane::Tile(tile)), |hole| {
                            label(kit, hole, title, size, bottom);
                        });
                        kit.mark(card, &[goal], Marked::Card);
                    });
                }
            });
        });
    });
}

/// Of the tile on the side.
fn small_title(format: Format) -> f32 {
    match format {
        Format::Wide | Format::Square => 5.4,
        Format::Tall => 4.4,
    }
}

fn title_size(format: Format) -> f32 {
    match format {
        Format::Wide => 7.6,
        Format::Square => 4.4,
        Format::Tall => 5.0,
    }
}

/// Only where another race can be chosen.
fn choice(
    kit: &Kit,
    card: &mut ChildSpawnerCommands,
    format: Format,
    offer: &Offer,
    language: Language,
) {
    if !offered(offer).has_choices() {
        return;
    }
    let texts = &language.texts().lobby;
    let row = Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        // A long name has a line of its own in a narrow tile.
        flex_wrap: FlexWrap::Wrap,
        column_gap: vmin(1.4),
        row_gap: vmin(0.8),
        margin: UiRect::top(vmin(1.2)),
        ..default()
    };
    let size = match format {
        Format::Square => 2.7,
        Format::Tall => 2.9,
        Format::Wide => 3.4,
    };
    card.spawn((Part::Choice, row)).with_children(|row| {
        let name = kit.text(language.of(&offer.cup().name), size);
        row.spawn((name, TextLayout::no_wrap()));
        kit.button(row, texts.change, Goal::Change, ());
    });
}

fn play(kit: &Kit, card: &mut ChildSpawnerCommands, format: Format, texts: &LobbyTexts) {
    let hole = match format {
        Format::Tall => Node {
            flex_grow: 1.0,
            flex_basis: vmin(0),
            ..default()
        },
        Format::Square | Format::Wide => Node {
            width: percent(100),
            aspect_ratio: Some(16.0 / 9.0),
            flex_shrink: 0.0,
            ..default()
        },
    };
    kit.hole(
        card,
        hole,
        None,
        (Part::Opening, Shows(Pane::Tile(Tile::Play))),
        |hole| {
            let below = Node {
                position_type: PositionType::Absolute,
                left: vmin(1.2),
                right: vmin(1.2),
                bottom: vmin(1.2),
                flex_direction: FlexDirection::Column,
                row_gap: vmin(1.4),
                ..default()
            };
            let warming = Node {
                align_self: AlignSelf::Center,
                ..default()
            };
            // The narrowest tile has them one above the other.
            let corner = Node {
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::FlexEnd,
                column_gap: vmin(2),
                row_gap: vmin(1.2),
                ..default()
            };
            hole.spawn(below).with_children(|below| {
                below
                    .spawn((warming, Part::Warming, Visibility::Hidden))
                    .with_children(|warming| kit.sticker(warming, texts.warming_up, 3.8, ()));
                corners(kit, below, corner, texts);
            });
        },
    );
    let foot = Node {
        flex_grow: match format {
            Format::Tall => 0.0,
            Format::Square | Format::Wide => 1.0,
        },
        align_items: AlignItems::Center,
        column_gap: vmin(1.4),
        margin: UiRect::top(vmin(1.6)),
        ..default()
    };
    card.spawn(foot).with_children(|foot| {
        let grows = Node {
            flex_grow: 1.0,
            flex_basis: vmin(0),
            min_width: vmin(0),
            ..default()
        };
        let size = match format {
            Format::Square => 2.7,
            Format::Tall | Format::Wide => 3.4,
        };
        foot.spawn((Part::Grid, kit.text("", size), grows));
        for (label, more) in [("−", -1), ("+", 1)] {
            kit.button(foot, label, Goal::Karts(more), Part::Resize);
        }
    });
}

/// The buttons of what this computer keeps.
fn corners(kit: &Kit, parent: &mut ChildSpawnerCommands, node: Node, texts: &LobbyTexts) {
    parent.spawn(node).with_children(|place| {
        for (goal, title) in [(TRACKS, texts.my_tracks), (RACES, texts.races)] {
            place.spawn(Node::default()).with_children(|place| {
                kit.button(place, title, goal, ());
                kit.mark(place, &[goal], Marked::Hole);
            });
        }
    });
}

/// At the bottom of a hole.
fn label(kit: &Kit, hole: &mut ChildSpawnerCommands, title: &str, size: f32, bottom: f32) {
    let below = Node {
        top: auto(),
        bottom: vmin(bottom),
        justify_content: JustifyContent::Center,
        ..cardboard::whole()
    };
    hole.spawn(below)
        .with_children(|below| kit.sticker(below, title, size, ()));
}

fn halves(kit: &Kit, parent: &mut ChildSpawnerCommands, format: Format, titles: [&str; 2]) {
    let size = match format {
        Format::Square | Format::Tall => 2.9,
        Format::Wide => 3.8,
    };
    let bottom = match format {
        Format::Tall => 0.7,
        Format::Square | Format::Wide => 1.8,
    };
    let entrances = [Entrance::Create, Entrance::Join];
    for (entrance, title) in entrances.into_iter().zip(titles) {
        let tile = Tile::Online(entrance);
        let goal = Goal::Tile(tile);
        let half = Node {
            flex_grow: 1.0,
            flex_basis: vmin(0),
            ..default()
        };
        kit.hole(
            parent,
            half,
            None,
            (Target(goal), Shows(Pane::Tile(tile))),
            |half| {
                label(kit, half, title, size, bottom);
                kit.mark(half, &[goal], Marked::Hole);
            },
        );
    }
}

/// Tells over both halves why neither can be pressed.
fn plate(kit: &Kit, parent: &mut ChildSpawnerCommands, words: &str) {
    let node = Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..cardboard::whole()
    };
    let plate = Node {
        padding: UiRect::axes(vmin(1.7), vmin(0.75)),
        border_radius: BorderRadius::all(vmin(1)),
        ..default()
    };
    let paper = BackgroundColor(kit.palette().paper);
    parent
        .spawn((Part::NoServer, node, Visibility::Hidden))
        .with_children(|node| {
            node.spawn((plate, paper))
                .with_child(kit.ink(words, 3.0, crate::paint::INK));
        });
}

fn away(kit: &Kit, card: &mut ChildSpawnerCommands, format: Format, title: &str, leave: &str) {
    let head = Node {
        flex_direction: match format {
            Format::Tall => FlexDirection::Row,
            Format::Square | Format::Wide => FlexDirection::Column,
        },
        column_gap: vmin(3),
        row_gap: vmin(1.4),
        ..default()
    };
    card.spawn(head).with_children(|head| {
        kit.sticker(head, title, small_title(format), ());
        head.spawn((Part::Code, Node::default(), Target(Goal::Code)))
            .with_children(|place| code::cells(kit, place, code::Cells::Room, format));
    });
    card.spawn((Part::Wait, kit.text("", 2.8)));
    let row = Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    };
    card.spawn(row).with_children(|row| {
        row.spawn((Part::Screens, kit.text("", 2.8)));
        kit.button(row, leave, CREATE, ());
    });
}

/// The hole through which the race is seen has the shape of the whole screen.
pub(super) fn shape(
    window: Query<&Window, With<PrimaryWindow>>,
    mut parts: Query<(&Part, &mut Node)>,
) {
    let Ok(window) = window.single() else { return };
    let size = window.size();
    let ratio = Some(size.x / size.y);
    for (_, mut node) in parts.iter_mut().filter(|(part, _)| **part == Part::Opening) {
        if node.aspect_ratio.is_some() && node.aspect_ratio != ratio {
            node.aspect_ratio = ratio;
        }
    }
}

pub(super) fn tell(
    place: Place,
    stage: Option<Res<Stage>>,
    settings: Res<Settings>,
    mut parts: Query<(&Part, &mut Visibility)>,
    mut titles: Query<(&Part, &mut Sticker)>,
) {
    let texts = &settings.texts().lobby;
    let room = place.room();
    for (part, mut visibility) in &mut parts {
        visibility.set_if_neq(shown(match part {
            Part::Warming => stage
                .as_ref()
                .is_some_and(|stage| stage.holds_back(&place.table)),
            Part::Halves => matches!(room, Room::Stranded | Room::Home),
            Part::NoServer => room == Room::Stranded,
            Part::Room => matches!(room, Room::Member | Room::Guest | Room::Refused),
            Part::Choice => place.can_change(),
            Part::Resize => !matches!(room, Room::Guest | Room::Refused),
            _ => continue,
        }));
    }
    let countdown = place.table.view().and_then(|view| view.wait.seconds());
    let title = match (countdown, room) {
        (Some(seconds), _) => (texts.countdown)(seconds),
        (None, Room::Guest) => texts.ready.into(),
        (None, _) if place.votes() => texts.vote.into(),
        (None, Room::Stranded | Room::Home | Room::Refused) => texts.play.into(),
        (None, Room::Member) => texts.start.into(),
    };
    for (_, mut sticker) in titles.iter_mut().filter(|(part, _)| **part == Part::Title) {
        if sticker.0 != title {
            sticker.0.clone_from(&title);
        }
    }
}

pub(super) fn tell_room(
    table: Res<Table>,
    (copied, time): (Res<Copied>, Res<Time<Real>>),
    versions: Res<Versions>,
    settings: Res<Settings>,
    mut lines: Query<(&Part, &mut Text)>,
    mut places: Query<(&Part, &mut Node)>,
) {
    let texts = settings.texts();
    let view = table.view();
    let grid = view.map_or(String::new(), |view| {
        let karts = view.grid.get();
        // One press is enough to play, so there is always a player.
        (texts.grid)(karts, karts.saturating_sub(players(view).max(1)))
    });
    for (part, mut line) in &mut lines {
        let told = match part {
            Part::Grid => grid.clone(),
            Part::Wait => match table.standing() {
                Standing::In(_) if copied.is_told(time.elapsed()) => texts.lobby.copied.into(),
                _ => standing(&table, &versions, texts).into(),
            },
            Part::Screens => match (table.standing(), view) {
                (Standing::In(_), Some(view)) => (texts.lobby.screens)(view.stations.len()),
                _ => String::new(),
            },
            _ => continue,
        };
        line.set_if_neq(Text(told));
    }
    let display = match table.standing() {
        Standing::In(_) => Display::Flex,
        _ => Display::None,
    };
    for (_, mut node) in places.iter_mut().filter(|(part, _)| **part == Part::Code) {
        if node.display != display {
            node.display = display;
        }
    }
}

fn standing(table: &Table, versions: &Versions, texts: &Texts) -> &'static str {
    let texts = &texts.lobby;
    match table.standing() {
        Standing::Home => "",
        Standing::Connecting => texts.entering,
        Standing::In(_) => (texts.wait)(match table.view() {
            Some(RoomView {
                stage: StageView::Race(_),
                ..
            }) => Wait::ForTheNextRace,
            Some(view) if view.governance == Governance::Host => Wait::ForTheHost,
            _ => Wait::ForEveryone,
        }),
        Standing::Refused(EntryRefusal::Version) => (texts.late)(versions.late()),
        Standing::Refused(reason) => (texts.refused)(reason),
    }
}
