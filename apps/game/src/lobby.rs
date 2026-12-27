use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use net::station::{Invitation, Road};
use protocol::invitation::RoomRequest;
use protocol::room::{RoomView, StageView};

use crate::Screen;
use crate::devices::{Devices, Half};
use crate::direct::Direct;
use crate::paint::{GameFont, INK, PAPER, PLAYERS};
use crate::phones::Phones;
use crate::players::{LocalPlayer, LocalPlayers};
use crate::qr_code::qr_code;
use crate::race::Follow;
use crate::set::Stage;
use crate::settings::{Settings, Theme};
use crate::table::{Server, Standing, Table, players};
use crate::texts::{Language, Texts, Wait};

pub fn plugin(app: &mut App) {
    app.init_resource::<LocalPlayers>()
        .init_resource::<GameFont>()
        .init_resource::<CodeField>()
        .init_resource::<Settings>()
        .add_systems(OnEnter(Screen::Lobby), (open, show).chain())
        .add_systems(
            Update,
            (
                (
                    join_and_start.run_if(resource_equals(CodeField::Closed)),
                    choose_room,
                )
                    .chain()
                    .before(Follow),
                show.before(list_players)
                    .before(tell_room)
                    .before(tell_grid)
                    .before(invite),
                (
                    list_players,
                    (tell_room, tell_grid),
                    invite.run_if(resource_exists::<Phones>),
                )
                    .after(Follow),
            )
                .run_if(in_state(Screen::Lobby).and_then(resource_exists::<Table>)),
        );
}

/// What has been typed of the code of a room.
#[derive(Debug, Default, PartialEq, Eq, Resource)]
pub enum CodeField {
    #[default]
    Closed,
    Typing(String),
    /// What was typed is no code.
    Wrong,
}

/// More than any way to write a code.
const LONGEST_CODE: usize = 12;

/// The texts of this screen, with the language and the theme they were written in.
#[derive(Component, PartialEq)]
struct Written(Language, Theme);

#[derive(Component)]
struct PlayerList;

/// Says which room this is.
#[derive(Component)]
struct RoomLine;

/// Says how many karts will race, or that the race is about to start.
#[derive(Component)]
struct GridLine;

/// Where phones are invited, and what it shows now.
#[derive(Component, Default)]
struct InvitationPanel(Option<Invitation>);

fn join_and_start(
    devices: Devices,
    mut players: ResMut<LocalPlayers>,
    mut table: ResMut<Table>,
    mut half: Local<Half>,
) {
    *half = devices.moving().unwrap_or(*half);
    for device in devices.joining() {
        players.toggle(device);
    }
    for device in devices.changing_option() {
        players.change_acceleration(device);
    }
    let more = devices.resizing();
    if more != 0 {
        table.resize(more);
    }
    if let Some(device) = devices.starter(*half) {
        if players.is_empty() && table.is_host() {
            players.toggle(device);
        }
        table.bring(players.len());
        table.start();
    }
}

/// F2 opens a room of the server, F4 asks for the code of one, and Escape comes home.
fn choose_room(
    keys: Res<ButtonInput<KeyCode>>,
    mut typed: MessageReader<KeyboardInput>,
    server: Option<Res<Server>>,
    mut table: ResMut<Table>,
    mut field: ResMut<CodeField>,
) {
    let typed: Vec<_> = typed.read().filter(|key| key.state.is_pressed()).collect();
    let Some(server) = server else { return };
    let go = |table: &mut Table, entry| {
        if let Err(e) = table.go(&server, entry) {
            error!("the server cannot be used: {e}");
        }
    };
    let mut field_now = std::mem::take(&mut *field);
    if let CodeField::Typing(mut code) = field_now {
        field_now = CodeField::Closed;
        for key in typed {
            match &key.logical_key {
                Key::Enter => {
                    match code.parse() {
                        Ok(code) => go(&mut table, RoomRequest::Join { code }),
                        Err(_) => field_now = CodeField::Wrong,
                    }
                    *field = field_now;
                    return;
                }
                Key::Escape => {
                    return;
                }
                Key::Backspace => {
                    code.pop();
                }
                Key::Character(letters) => {
                    let room = LONGEST_CODE.saturating_sub(code.chars().count());
                    code.extend(letters.chars().filter(|c| !c.is_control()).take(room));
                }
                _ => {}
            }
        }
        *field = CodeField::Typing(code);
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        table.go_home();
    } else if keys.just_pressed(KeyCode::F2) && table.is_home() {
        go(&mut table, RoomRequest::Create);
    } else if keys.just_pressed(KeyCode::F4) {
        field_now = CodeField::Typing(String::new());
    } else {
        *field = field_now;
        return;
    }
    *field = match field_now {
        CodeField::Wrong => CodeField::Closed,
        other => other,
    };
}

fn tell_room(
    table: Res<Table>,
    server: Option<Res<Server>>,
    field: Res<CodeField>,
    settings: Res<Settings>,
    mut line: Single<&mut Text, With<RoomLine>>,
) {
    let texts = settings.texts();
    let told = match (&*field, server) {
        (_, None) => String::new(),
        (CodeField::Typing(code), _) => (texts.code)(&code.to_uppercase()),
        (CodeField::Wrong, _) => texts.wrong_code.into(),
        (CodeField::Closed, _) => describe(&table, texts),
    };
    line.set_if_neq(Text(told));
}

fn tell_grid(
    table: Res<Table>,
    stage: Option<Res<Stage>>,
    settings: Res<Settings>,
    mut line: Single<&mut Text, With<GridLine>>,
) {
    let texts = settings.texts();
    if stage.is_some_and(|stage| stage.holds_back(&table)) {
        line.set_if_neq(Text(texts.warming_up.into()));
        return;
    }
    let told = table.view().map_or(String::new(), |view| {
        let karts = view.grid.get();
        let grid = (texts.grid)(karts, karts.saturating_sub(players(view)));
        if table.is_host() {
            format!("{grid}. {}", texts.resize)
        } else {
            grid
        }
    });
    line.set_if_neq(Text(told));
}

fn describe(table: &Table, texts: &Texts) -> String {
    match table.standing() {
        Standing::Home => texts.rooms.into(),
        Standing::Connecting => texts.entering.into(),
        Standing::In(code) => {
            let wait = match table.view() {
                Some(RoomView {
                    stage: StageView::Race(_),
                    ..
                }) => Wait::ForTheNextRace,
                _ if table.is_host() => Wait::ForThisScreen,
                _ => Wait::ForTheFirstScreen,
            };
            (texts.room)(&code.to_string(), wait)
        }
        Standing::Refused(reason) => (texts.refused)(reason),
    }
}

fn open(mut commands: Commands) {
    let camera = (Camera2d, Msaa::Off, Direct);
    commands.spawn((DespawnOnExit(Screen::Lobby), IsDefaultUiCamera, camera));
}

/// Writes the texts, and again when the language or the theme changes.
fn show(
    mut commands: Commands,
    font: Res<GameFont>,
    settings: Res<Settings>,
    written: Query<(Entity, &Written)>,
) {
    let now = Written(settings.language(), settings.theme());
    if written.iter().any(|(_, before)| *before == now) {
        return;
    }
    for (old, _) in &written {
        commands.entity(old).despawn();
    }
    let texts = settings.texts();
    let palette = settings.theme().palette();
    let text = |text: &str, size| {
        (
            Text::new(text),
            font.sized(FontSize::VMin(size)),
            TextColor(palette.text),
            TextLayout::justify(Justify::Center),
        )
    };
    commands.spawn((
        DespawnOnExit(Screen::Lobby),
        now,
        Node {
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceEvenly,
            ..default()
        },
        BackgroundColor(palette.ground),
        children![
            text("Grand Petit Prix", 13.0),
            text(texts.join, 4.5),
            (RoomLine, text("", 3.4)),
            (
                Node {
                    column_gap: vmin(6.0),
                    align_items: AlignItems::Center,
                    min_height: vmin(16.0),
                    ..default()
                },
                children![
                    (
                        InvitationPanel::default(),
                        Node {
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            row_gap: vmin(1.0),
                            ..default()
                        },
                    ),
                    (
                        PlayerList,
                        Listed::default(),
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: vmin(0.6),
                            ..default()
                        },
                    ),
                ],
            ),
            (GridLine, text("", 3.4)),
            text(texts.help, 2.8),
        ],
    ));
}

fn invite(
    mut commands: Commands,
    font: Res<GameFont>,
    phones: Res<Phones>,
    settings: Res<Settings>,
    mut images: ResMut<Assets<Image>>,
    panel: Single<(Entity, &mut InvitationPanel)>,
) {
    let (entity, mut panel) = panel.into_inner();
    let invitation = phones.0.invitation();
    if panel.0.as_ref() == Some(&invitation) {
        return;
    }
    let texts = settings.texts();
    let (code, line) = match &invitation {
        Invitation::Open(address) => (qr_code(address), texts.scan),
        Invitation::Unavailable => (None, texts.no_phones),
    };
    commands
        .entity(entity)
        .despawn_children()
        .with_children(|panel| {
            if let Some(code) = code {
                panel.spawn((
                    ImageNode::new(images.add(code)),
                    Node {
                        width: vmin(32.0),
                        height: vmin(32.0),
                        ..default()
                    },
                ));
            }
            panel.spawn((
                Text::new(line),
                font.sized(FontSize::VMin(2.8)),
                TextColor(settings.theme().palette().text),
            ));
        });
    panel.0 = Some(invitation);
}

/// The players shown now, with their number in the room.
#[derive(Component, Default, PartialEq)]
struct Listed(Vec<(Option<usize>, String)>);

/// Everyone in the room, in the order of the numbers.
fn everyone(
    players: &LocalPlayers,
    phones: Option<&Phones>,
    table: &Table,
    texts: &Texts,
) -> Vec<(Option<usize>, String)> {
    let mut places = table.places();
    let first = places.start;
    let local: Vec<_> = players
        .iter()
        .map(|player| (places.next(), told(player, phones, texts)))
        .collect();
    let Some(view) = table.view() else {
        return local;
    };
    let mut all: Vec<_> = (0..first)
        .map(|n| (Some(n), texts.elsewhere.into()))
        .collect();
    let after = view.stations.iter().skip(usize::from(view.you) + 1);
    let after: usize = after.copied().map(usize::from).sum();
    let next = first + local.iter().filter(|(place, _)| place.is_some()).count();
    all.extend(local);
    all.extend((next..next + after).map(|n| (Some(n), texts.elsewhere.into())));
    all
}

fn told(player: &LocalPlayer, phones: Option<&Phones>, texts: &Texts) -> String {
    match player {
        LocalPlayer::Holding { acceleration, .. } => {
            (texts.accelerating)(player.controller(texts), *acceleration)
        }
        LocalPlayer::Phone(key) => match phones.and_then(|phones| phones.0.road(*key)) {
            Some(Road::Relayed) => texts.relayed_phone.into(),
            Some(Road::Direct) | None => player.controller(texts).into(),
        },
    }
}

fn list_players(
    mut commands: Commands,
    font: Res<GameFont>,
    players: Res<LocalPlayers>,
    phones: Option<Res<Phones>>,
    table: Res<Table>,
    settings: Res<Settings>,
    list: Single<(Entity, &mut Node, &mut Listed)>,
) {
    let (list, mut node, mut listed) = list.into_inner();
    let texts = settings.texts();
    let palette = settings.theme().palette();
    if !listed.set_if_neq(Listed(everyone(&players, phones.as_deref(), &table, texts))) {
        return;
    }
    // An empty list would still keep its gap.
    node.display = if listed.0.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    commands
        .entity(list)
        .despawn_children()
        .with_children(|list| {
            for (place, controls) in &listed.0 {
                let (color, ink, line) = match place {
                    Some(place) => (
                        PLAYERS.get(*place).copied().unwrap_or(PAPER),
                        INK,
                        format!("{}   {controls}", place + 1),
                    ),
                    None => (
                        palette.ground,
                        palette.text,
                        (texts.without_place)(controls),
                    ),
                };
                list.spawn((
                    Node {
                        padding: UiRect::axes(vmin(2.0), vmin(0.6)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(color),
                    children![(
                        Text::new(line),
                        font.sized(FontSize::VMin(2.6)),
                        TextColor(ink),
                    )],
                ));
            }
        });
}
