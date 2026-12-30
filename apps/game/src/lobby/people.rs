//! Who plays, and how to join them. It never moves from one screen of the menu to the next.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use net::station::{Invitation, Road};
use protocol::room::{Reach, StationView};
use sim::{Player, Readiness, Stance, Wish};
use track::GRID_PLACES;

use super::front::Goal;
use super::hands::{Hands, Target};
use super::portraits::{self, Album, Likeness, Party};
use crate::cardboard::{self, Kit, Workbench};
use crate::choice::Offer;
use crate::devices::{Acceleration, Device};
use crate::paint::{INK, PAPER, PLAYERS};
use crate::phones::Phones;
use crate::players::{Control, LocalPlayer, LocalPlayers};
use crate::qr_code::qr_code;
use crate::settings::Settings;
use crate::table::Table;
use crate::texts::{Cap, Language, LobbyTexts, Texts};

/// Where phones are invited, and what it shows now.
#[derive(Component, Default)]
pub(super) struct Panel(Option<Invitation>);

/// Above the keys that join.
#[derive(Component)]
pub(super) struct How;

const READY: Color = Color::srgb(0.13, 0.5, 0.27);

/// More would not fit under the whole line.
const FEW: usize = 6;

pub(super) fn spawn(kit: &Kit, menu: &mut ChildSpawnerCommands, texts: &Texts) {
    let column = Node {
        flex_direction: FlexDirection::Column,
        ..default()
    };
    let rail = Node {
        position_type: PositionType::Absolute,
        right: vmin(5),
        top: vmin(4),
        width: vmin(33),
        bottom: vmin(13),
        row_gap: vmin(1.4),
        ..column.clone()
    };
    let caps = Node {
        // Its second line would not count in the height otherwise.
        width: percent(100),
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        column_gap: vmin(0.7),
        row_gap: vmin(0.5),
        ..default()
    };
    let how = Node {
        align_items: AlignItems::Center,
        row_gap: vmin(0.5),
        ..column.clone()
    };
    menu.spawn(rail).with_children(|rail| {
        rail.spawn((
            Panel::default(),
            Node {
                justify_content: JustifyContent::Center,
                ..default()
            },
        ));
        rail.spawn(how).with_children(|how| {
            let words = kit.text(texts.lobby.scan, 2.6);
            how.spawn((How, words, TextLayout::justify(Justify::Center)));
            how.spawn((How, caps)).with_children(|caps| {
                for cap in [Cap::Space, Cap::RightShift, Cap::Rb] {
                    kit.key(caps, (texts.lobby.cap)(cap), 2.6);
                }
            });
            let again = Node {
                justify_content: JustifyContent::Center,
                ..default()
            };
            how.spawn((How, again))
                .with_child(kit.text(texts.lobby.again, 2.2));
        });
        rail.spawn((
            Listed::default(),
            Node {
                row_gap: vmin(0.55),
                ..column
            },
        ));
    });
}

pub(super) fn invite(
    mut commands: Commands,
    phones: Res<Phones>,
    bench: Workbench,
    mut images: ResMut<Assets<Image>>,
    panel: Single<(Entity, &mut Panel)>,
) {
    let (entity, mut panel) = panel.into_inner();
    let invitation = phones.0.invitation();
    if panel.0.as_ref() == Some(&invitation) {
        return;
    }
    let kit = bench.kit();
    let code = match &invitation {
        Invitation::Open(address) => qr_code(address),
        Invitation::Unavailable => None,
    };
    let mut place = commands.entity(entity);
    place.despawn_children();
    if let Some(code) = code {
        let node = Node {
            width: vmin(25),
            height: vmin(25),
            ..default()
        };
        let shadow = BoxShadow::new(kit.palette().shadow, vmin(0), vmin(0.5), vmin(0), vmin(0.8));
        place.with_child((ImageNode::new(images.add(code)), node, shadow));
    } else {
        let words = kit.text(bench.settings.texts().lobby.no_phones, 2.6);
        place.with_child((words, TextLayout::justify(Justify::Center)));
    }
    panel.0 = Some(invitation);
}

/// The players shown now.
#[derive(Component, Default, PartialEq)]
pub(super) struct Listed(Vec<Person>);

#[derive(PartialEq)]
struct Person {
    /// None until a place is free, and for someone away.
    place: Option<usize>,
    /// Among those of this screen, who can be dressed from here.
    rank: Option<usize>,
    reach: Reach,
    readiness: Readiness,
    name: &'static str,
    /// What they drive with.
    keys: &'static str,
    below: Below,
}

/// Under the name of a player.
#[derive(PartialEq)]
enum Below {
    Nothing,
    /// That they are ready, or where they want to race.
    Said(String),
    /// How they accelerate, after the key that changes it. A phone has it on its page.
    Acceleration(Cap, Acceleration),
}

/// Someone in the room.
enum Who<'a> {
    /// By their rank on this screen.
    Here(usize, &'a LocalPlayer),
    Elsewhere(&'a Player),
    /// Disconnected, and not in the next race.
    Away(&'a Player),
}

/// The players of a station of the room, numbered as they play. Those of an away station are not.
fn seats<'a>(
    station: &'a StationView,
    numbers: &mut impl Iterator<Item = usize>,
) -> Vec<(Option<usize>, Who<'a>)> {
    let seat = |player| match station.reach {
        Reach::Here => (numbers.next(), Who::Elsewhere(player)),
        Reach::Away => (None, Who::Away(player)),
    };
    station.players.iter().map(seat).collect()
}

#[derive(SystemParam)]
pub(super) struct People<'w> {
    players: Res<'w, LocalPlayers>,
    phones: Option<Res<'w, Phones>>,
    table: Res<'w, Table>,
    hands: Res<'w, Hands>,
    offer: Res<'w, Offer>,
}

impl People<'_> {
    /// Everyone in the room, in the order of the numbers. Those away have no number.
    fn all(&self) -> Vec<(Option<usize>, Who<'_>)> {
        let mut places = self.table.places();
        let first = places.start;
        let local = self.players.iter().enumerate();
        let local: Vec<_> = local
            .map(|(rank, player)| (places.next(), Who::Here(rank, player)))
            .collect();
        let Some(view) = self.table.view() else {
            return local;
        };
        let you = usize::from(view.you);
        let next = first + local.iter().filter(|(place, _)| place.is_some()).count();
        let (before, after) = view.stations.split_at(you);
        let mut numbers = 0..;
        let before = before
            .iter()
            .flat_map(|station| seats(station, &mut numbers));
        let mut numbers = next..;
        let after = after
            .iter()
            .skip(1)
            .flat_map(|station| seats(station, &mut numbers));
        before.chain(local).chain(after).collect()
    }

    /// `mine` is what whoever comes first on this screen would have.
    pub(super) fn party(&self, mine: Wish) -> Party {
        let own = self.table.places().start.min(GRID_PLACES - 1);
        let all = self.all().into_iter().filter_map(|(place, who)| {
            let wish = match who {
                Who::Here(_, player) => player.wish,
                Who::Elsewhere(player) | Who::Away(player) => player.wish,
            };
            let place = place.filter(|place| *place < GRID_PLACES)?;
            Some((place, wish.at(place)))
        });
        let mut all: Vec<_> = all.collect();
        if all.iter().all(|(place, _)| *place != own) {
            all.push((own, mine.at(own)));
        }
        Party { own, all }
    }

    /// What everyone says, with their number.
    pub(super) fn stances(&self) -> Vec<(usize, Stance)> {
        let all = self.all().into_iter().filter_map(|(place, who)| {
            let stance = match who {
                Who::Here(_, player) => &player.stance,
                Who::Elsewhere(player) | Who::Away(player) => &player.stance,
            };
            Some((place?, stance.clone()))
        });
        all.collect()
    }

    fn said(&self, stance: &Stance, language: Language) -> Option<String> {
        let ready = language.texts().lobby.ready;
        match stance {
            Stance::Preparing => None,
            Stance::Ready => Some(ready.into()),
            Stance::Voted(cup) => {
                let cup = self.offer.cups().find(|listed| listed.id == *cup);
                Some(cup.map_or(ready, |cup| language.of(&cup.name)).into())
            }
        }
    }

    fn person(&self, place: Option<usize>, who: Who, settings: &Settings) -> Person {
        let language = settings.language();
        let texts = &language.texts().lobby;
        let (rank, stance) = match &who {
            Who::Here(rank, player) => (Some(*rank), &player.stance),
            Who::Elsewhere(player) | Who::Away(player) => (None, &player.stance),
        };
        let reach = match who {
            Who::Away(_) => Reach::Away,
            Who::Here(..) | Who::Elsewhere(_) => Reach::Here,
        };
        let (name, keys, acceleration) = match who {
            Who::Elsewhere(_) | Who::Away(_) => (texts.elsewhere, "", None),
            Who::Here(_, player) => match player.control {
                Control::Holding {
                    device,
                    acceleration,
                } => {
                    let keys = match device {
                        Device::Keyboard(half) => half.printed(self.hands.letters(language), texts),
                        Device::Gamepad(_) => "",
                    };
                    let option = Below::Acceleration(device.option(), acceleration);
                    ((texts.device)(device), keys, Some(option))
                }
                Control::Phone(key) => {
                    let phones = self.phones.as_ref();
                    let road = phones.and_then(|phones| phones.0.road(key));
                    let name = match road {
                        Some(Road::Relayed) => texts.relayed_phone,
                        Some(Road::Direct) | None => texts.phone,
                    };
                    (name, "", None)
                }
            },
        };
        let said = match (reach, place) {
            (Reach::Away, _) => None,
            (Reach::Here, None) => Some(texts.without_place.into()),
            (Reach::Here, Some(_)) => self.said(stance, language),
        };
        Person {
            place,
            rank,
            reach,
            readiness: stance.readiness(),
            name,
            keys,
            below: said.map_or(acceleration.unwrap_or(Below::Nothing), Below::Said),
        }
    }
}

pub(super) fn list(
    mut commands: Commands,
    people: People,
    bench: Workbench,
    album: Res<Album>,
    list: Single<(Entity, &mut Listed)>,
    mut how: Query<(&mut Node, Option<&mut Text>), With<How>>,
) {
    let (entity, mut listed) = list.into_inner();
    let all = people.all().into_iter();
    let now = all.map(|(place, who)| people.person(place, who, &bench.settings));
    if !listed.set_if_neq(Listed(now.collect())) {
        return;
    }
    let kit = bench.kit();
    let texts = &bench.settings.texts().lobby;
    let is_crowded = listed.0.len() > FEW;
    for (mut node, words) in &mut how {
        if let Some(mut words) = words {
            let scan = if is_crowded {
                texts.scan_only
            } else {
                texts.scan
            };
            words.set_if_neq(Text(scan.into()));
        } else {
            node.display = if is_crowded {
                Display::None
            } else {
                Display::Flex
            };
        }
    }
    commands
        .entity(entity)
        .despawn_children()
        .with_children(|list| {
            for person in &listed.0 {
                self::person(&kit, list, person, &album, texts, is_crowded);
            }
        });
}

fn person(
    kit: &Kit,
    list: &mut ChildSpawnerCommands,
    person: &Person,
    album: &Album,
    texts: &LobbyTexts,
    is_crowded: bool,
) {
    let (portrait, name, below) = if is_crowded {
        (0.75 * portraits::SIZE, 1.9, 1.9)
    } else {
        (portraits::SIZE, 2.4, 2.1)
    };
    let row = Node {
        align_items: AlignItems::Center,
        column_gap: vmin(1),
        ..default()
    };
    let words = Node {
        flex_grow: 1.0,
        flex_basis: vmin(0),
        flex_direction: FlexDirection::Column,
        ..default()
    };
    let line = Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    };
    let option = Node {
        align_items: AlignItems::Center,
        column_gap: vmin(0.6),
        ..default()
    };
    list.spawn(row).with_children(|row| {
        self::portrait(kit, row, person, album, portrait);
        row.spawn(words).with_children(|words| {
            words.spawn(line).with_children(|line| {
                line.spawn((kit.text(person.name, name), TextLayout::no_wrap()));
                line.spawn((kit.text(person.keys, name), TextLayout::no_wrap()));
            });
            match &person.below {
                Below::Nothing => {}
                Below::Said(said) => {
                    words.spawn((kit.text(said, below), TextLayout::no_wrap()));
                }
                Below::Acceleration(cap, acceleration) => {
                    words.spawn(option).with_children(|option| {
                        if !is_crowded {
                            kit.key(option, (texts.cap)(*cap), below);
                        }
                        let says = kit.text((texts.acceleration)(*acceleration), below);
                        option.spawn((says, TextLayout::no_wrap()));
                    });
                }
            }
        });
    });
}

/// What a player drives, below their number. Those of this screen have the look of a button.
fn portrait(kit: &Kit, row: &mut ChildSpawnerCommands, person: &Person, album: &Album, size: Vec2) {
    let palette = kit.palette();
    let frame = Node {
        width: vmin(size.x),
        height: vmin(size.y),
        border: UiRect::all(vmin(0.4)),
        border_radius: BorderRadius::all(vmin(1)),
        flex_shrink: 0.0,
        ..default()
    };
    let picture = Node {
        border_radius: BorderRadius::all(vmin(0.6)),
        ..cardboard::whole()
    };
    let corner = Node {
        position_type: PositionType::Absolute,
        left: vmin(-0.5),
        bottom: vmin(-0.4),
        ..default()
    };
    let corner_mark = Node {
        position_type: PositionType::Absolute,
        right: vmin(-0.3 * size.y),
        bottom: vmin(-0.2 * size.y),
        ..default()
    };
    let edge = match person.rank {
        Some(_) => palette.paper,
        None => Color::NONE,
    };
    let mut frame = row.spawn((frame, BackgroundColor(palette.cut), BorderColor::all(edge)));
    if let Some(rank) = person.rank {
        frame.insert(Target(Goal::Portrait(rank)));
    }
    frame.with_children(|frame| {
        if let Some(place) = person.place {
            frame.spawn((Likeness(place), album.portrait(place), picture));
        }
        frame.spawn(corner).with_children(|corner| {
            let size = 0.5 * size.y;
            badge(kit, corner, person.place, size);
        });
        match (person.reach, person.readiness) {
            (Reach::Away, _) => {
                frame.spawn(corner_mark).with_children(|mark| {
                    cardboard::unlinked(mark, 0.35 * size.y);
                });
            }
            (Reach::Here, Readiness::Ready) => tick(frame, 0.35 * size.y),
            (Reach::Here, _) => {}
        }
    });
}

/// How wide a badge is on a shelf.
pub(super) const BADGE: f32 = 4.0;

/// The number of a player, in the colour of their kart.
pub(super) fn badge<'a>(
    kit: &Kit,
    row: &'a mut ChildSpawnerCommands,
    place: Option<usize>,
    size: f32,
) -> EntityCommands<'a> {
    let badge = Node {
        width: vmin(size),
        height: vmin(size),
        border: UiRect::all(vmin(0.1 * size)),
        border_radius: BorderRadius::MAX,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        flex_shrink: 0.0,
        ..default()
    };
    let paper = kit.palette().paper;
    let color = place.and_then(|place| PLAYERS.get(place).copied());
    let number = place.map_or("–".into(), |place| (place + 1).to_string());
    let mut badge = row.spawn((
        badge,
        BackgroundColor(color.unwrap_or(paper)),
        BorderColor::all(paper),
    ));
    badge.with_child(kit.ink(number, 0.65 * size, INK));
    badge
}

/// In the lower corner of a portrait.
fn tick(portrait: &mut ChildSpawnerCommands, size: f32) {
    let disc = Node {
        position_type: PositionType::Absolute,
        right: vmin(-0.3 * size),
        bottom: vmin(-0.2 * size),
        width: vmin(size),
        height: vmin(size),
        border_radius: BorderRadius::MAX,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    };
    // Two sides of a small rectangle that is turned.
    let mark = Node {
        width: vmin(0.34 * size),
        height: vmin(0.62 * size),
        margin: UiRect::bottom(vmin(0.14 * size)),
        border: UiRect {
            right: vmin(0.15 * size),
            bottom: vmin(0.15 * size),
            ..default()
        },
        ..default()
    };
    portrait.spawn((disc, BackgroundColor(READY))).with_child((
        mark,
        BorderColor::all(PAPER),
        UiTransform::from_rotation(Rot2::degrees(45.0)),
    ));
}
