//! Who plays, and how to join them. It never moves from one screen of the menu to the next.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use net::station::{Invitation, Road};
use sim::{Readiness, Stance};

use super::hands::Hands;
use crate::cardboard::{Kit, Workbench};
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
    /// None until a place is free.
    place: Option<usize>,
    readiness: Readiness,
    name: &'static str,
    /// What drives, or what else has to be known.
    detail: String,
    /// How they accelerate, after the key that changes it. A phone has it on its page.
    acceleration: Option<(Cap, Acceleration)>,
}

impl Person {
    fn elsewhere(place: usize, stance: &Stance, said: Option<&str>, texts: &Texts) -> Self {
        Self {
            place: Some(place),
            readiness: stance.readiness(),
            name: texts.lobby.elsewhere,
            detail: said.unwrap_or_default().into(),
            acceleration: None,
        }
    }

    fn here(
        place: Option<usize>,
        player: &LocalPlayer,
        said: Option<&str>,
        phones: Option<&Phones>,
        hands: &Hands,
        settings: &Settings,
    ) -> Self {
        let texts = &settings.texts().lobby;
        let (name, detail, acceleration) = match &player.control {
            Control::Holding {
                device,
                acceleration,
            } => {
                let keys = match device {
                    Device::Keyboard(half) => {
                        let letters = hands.letters(settings.language());
                        half.printed(letters, texts)
                    }
                    Device::Gamepad(_) => "",
                };
                let acceleration = Some((device.option(), *acceleration));
                ((texts.device)(*device), keys, acceleration)
            }
            Control::Phone(key) => {
                let road = phones.and_then(|phones| phones.0.road(*key));
                let name = match road {
                    Some(Road::Relayed) => texts.relayed_phone,
                    Some(Road::Direct) | None => texts.phone,
                };
                (name, "", None)
            }
        };
        Self {
            place,
            readiness: player.stance.readiness(),
            name,
            detail: match place {
                None => texts.without_place.into(),
                Some(_) => said.unwrap_or(detail).into(),
            },
            acceleration: place.and(acceleration),
        }
    }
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
    /// That a player is ready, or where they want to race.
    fn said<'a>(&'a self, stance: &Stance, language: Language) -> Option<&'a str> {
        match stance {
            Stance::Preparing => None,
            Stance::Ready => Some(language.texts().lobby.ready),
            Stance::Voted(cup) => {
                let cup = self.offer.cups().find(|listed| listed.id == *cup);
                Some(cup.map_or(language.texts().lobby.ready, |cup| language.of(&cup.name)))
            }
        }
    }

    /// Everyone in the room, in the order of the numbers.
    fn all(&self, settings: &Settings) -> Vec<Person> {
        let mut places = self.table.places();
        let first = places.start;
        let phones = self.phones.as_deref();
        let language = settings.language();
        let here = |player: &LocalPlayer| {
            let said = self.said(&player.stance, language);
            Person::here(places.next(), player, said, phones, &self.hands, settings)
        };
        let local: Vec<_> = self.players.iter().map(here).collect();
        let Some(view) = self.table.view() else {
            return local;
        };
        let elsewhere = |(place, stance): (usize, &Stance)| {
            Person::elsewhere(place, stance, self.said(stance, language), settings.texts())
        };
        let you = usize::from(view.you);
        let before = view.stations.iter().take(you).flatten();
        let after = view.stations.iter().skip(you + 1).flatten();
        let next = first + local.iter().filter(|person| person.place.is_some()).count();
        (0..)
            .zip(before)
            .map(elsewhere)
            .chain(local)
            .chain((next..).zip(after).map(elsewhere))
            .collect()
    }
}

pub(super) fn list(
    mut commands: Commands,
    people: People,
    bench: Workbench,
    list: Single<(Entity, &mut Listed)>,
    mut how: Query<(&mut Node, Option<&mut Text>), With<How>>,
) {
    let (entity, mut listed) = list.into_inner();
    let now = people.all(&bench.settings);
    if !listed.set_if_neq(Listed(now)) {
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
                self::person(&kit, list, person, texts, is_crowded);
            }
        });
}

fn person(
    kit: &Kit,
    list: &mut ChildSpawnerCommands,
    person: &Person,
    texts: &LobbyTexts,
    is_crowded: bool,
) {
    let row = Node {
        align_items: AlignItems::Center,
        column_gap: vmin(1.1),
        ..default()
    };
    let words = Node {
        flex_grow: 1.0,
        flex_basis: vmin(0),
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::SpaceBetween,
        column_gap: vmin(0.8),
        ..default()
    };
    let option = Node {
        align_items: AlignItems::Center,
        column_gap: vmin(0.6),
        ..default()
    };
    list.spawn(row).with_children(|row| {
        let mut badge = badge(kit, row, person.place, BADGE);
        if person.readiness == Readiness::Ready {
            badge.with_children(|badge| tick(badge, 0.62 * BADGE));
        }
        row.spawn(words).with_children(|words| {
            words.spawn((kit.text(person.name, 2.6), TextLayout::no_wrap()));
            words.spawn((kit.text(&person.detail, 2.6), TextLayout::no_wrap()));
            let Some((cap, acceleration)) = person.acceleration else {
                return;
            };
            let says = (texts.acceleration)(acceleration);
            match acceleration {
                _ if !is_crowded => {
                    words.spawn(option).with_children(|option| {
                        kit.key(option, (texts.cap)(cap), 2.2);
                        option.spawn((kit.text(says, 2.2), TextLayout::no_wrap()));
                    });
                }
                Acceleration::Manual => {
                    words.spawn((kit.text(says, 2.2), TextLayout::no_wrap()));
                }
                Acceleration::Automatic => {}
            }
        });
    });
}

/// How wide a badge is in the list.
pub(super) const BADGE: f32 = 4.0;

/// The number of a player, in the colour of their kart.
pub(super) fn badge<'a>(
    kit: &Kit,
    row: &'a mut ChildSpawnerCommands,
    place: Option<usize>,
    size: f32,
) -> EntityCommands<'a> {
    // A head can take the place of the number without moving the list.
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

fn tick(badge: &mut ChildSpawnerCommands, size: f32) {
    let disc = Node {
        position_type: PositionType::Absolute,
        right: vmin(-0.45 * size),
        bottom: vmin(-0.35 * size),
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
    badge.spawn((disc, BackgroundColor(READY))).with_child((
        mark,
        BorderColor::all(PAPER),
        UiTransform::from_rotation(Rot2::degrees(45.0)),
    ));
}
