use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use net::station::Invitation;
use protocol::invitation::{EntryRefusal, RoomRequest};
use protocol::room::{RoomView, StageView};

use crate::Screen;
use crate::devices::{Acceleration, Devices};
use crate::paint::{GameFont, INK, PAPER, PLAYERS};
use crate::phones::Phones;
use crate::players::{LocalPlayer, LocalPlayers};
use crate::qr_code::qr_code;
use crate::race::Follow;
use crate::table::{Server, Standing, Table};

const HELP: &str = "Clavier, moitié gauche : ZQSD ou WASD, dérapage Espace, accélération E
Clavier, moitié droite : flèches, dérapage Maj droite, accélération Ctrl droit
Manette : stick, A et B, dérapage R1, accélération Y

Entrée ou Start pour partir, Échap pour revenir ici, F11 pour le plein écran";
const ROOMS: &str = "F2 pour jouer en ligne avec des amis, F4 pour les rejoindre avec leur code";

pub fn plugin(app: &mut App) {
    app.init_resource::<LocalPlayers>()
        .init_resource::<GameFont>()
        .init_resource::<CodeField>()
        .add_systems(OnEnter(Screen::Lobby), show)
        .add_systems(
            Update,
            (
                (
                    join_and_start.run_if(resource_equals(CodeField::Closed)),
                    choose_room,
                )
                    .chain()
                    .before(Follow),
                (
                    list_players,
                    tell_room,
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

#[derive(Component)]
struct PlayerList;

/// Says which room this is.
#[derive(Component)]
struct RoomLine;

/// Where phones are invited, and what it shows now.
#[derive(Component, Default)]
struct InvitationPanel(Option<Invitation>);

pub fn join_and_start(
    devices: Devices,
    mut players: ResMut<LocalPlayers>,
    mut table: ResMut<Table>,
) {
    for device in devices.joining() {
        players.toggle(device);
    }
    for device in devices.changing_option() {
        players.change_acceleration(device);
    }
    if devices.starting() {
        table.bring(players.len());
        table.start();
    }
}

/// F2 opens a room of the server, F4 asks for the code of one, and Escape comes home.
pub fn choose_room(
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
    mut line: Single<&mut Text, With<RoomLine>>,
) {
    let told = match (&*field, server) {
        (_, None) => String::new(),
        (CodeField::Typing(code), _) => format!("Code du salon : {}_", code.to_uppercase()),
        (CodeField::Wrong, _) => "Ce n'est pas un code de salon. F4 pour recommencer".into(),
        (CodeField::Closed, _) => describe(&table),
    };
    line.set_if_neq(Text(told));
}

fn describe(table: &Table) -> String {
    let refused = match table.standing() {
        Standing::Home => return ROOMS.into(),
        Standing::Connecting => return "Connexion au salon…".into(),
        Standing::In(code) => {
            let wait = match table.view() {
                Some(RoomView {
                    stage: StageView::Race(_),
                    ..
                }) => "une course est en cours, vous jouerez la prochaine",
                _ if table.is_host() => "vous lancez la course",
                _ => "le premier écran du salon lance la course",
            };
            return format!("Salon {code} : {wait}");
        }
        Standing::Refused(reason) => reason,
    };
    let reason = match refused {
        EntryRefusal::UnknownRoom => "Aucun salon n'a ce code",
        EntryRefusal::RoomFull => "Ce salon est complet",
        EntryRefusal::Busy => "Le serveur est occupé, réessayez dans une minute",
        EntryRefusal::Version => "Le jeu et le serveur n'ont pas la même version",
    };
    format!("{reason}. Échap pour revenir")
}

fn show(mut commands: Commands, font: Res<GameFont>) {
    commands.spawn((
        DespawnOnExit(Screen::Lobby),
        IsDefaultUiCamera,
        Camera2d,
        Camera {
            clear_color: PAPER.into(),
            ..default()
        },
    ));
    let text = |text: &str, size| {
        (
            Text::new(text),
            font.sized(FontSize::VMin(size)),
            TextColor(INK),
            TextLayout::justify(Justify::Center),
        )
    };
    commands.spawn((
        DespawnOnExit(Screen::Lobby),
        Node {
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceEvenly,
            ..default()
        },
        children![
            text("Karting", 13.0),
            text("Appuyez sur votre touche de dérapage pour jouer", 4.5),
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
            text(HELP, 2.8),
        ],
    ));
}

fn invite(
    mut commands: Commands,
    font: Res<GameFont>,
    phones: Res<Phones>,
    mut images: ResMut<Assets<Image>>,
    panel: Single<(Entity, &mut InvitationPanel)>,
) {
    let (entity, mut panel) = panel.into_inner();
    let invitation = phones.0.invitation();
    if panel.0.as_ref() == Some(&invitation) {
        return;
    }
    let (code, line) = match &invitation {
        Invitation::Open(address) => (qr_code(address), "Ou scannez avec un téléphone"),
        Invitation::Unavailable => (None, "Téléphones : serveur injoignable"),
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
                TextColor(INK),
            ));
        });
    panel.0 = Some(invitation);
}

/// The players shown now, with their number in the room.
#[derive(Component, Default, PartialEq)]
struct Listed(Vec<(Option<usize>, String)>);

/// Everyone in the room, in the order of the numbers.
fn everyone(players: &LocalPlayers, table: &Table) -> Vec<(Option<usize>, String)> {
    let mut places = table.places();
    let first = places.start;
    let local: Vec<_> = players
        .iter()
        .map(|player| (places.next(), told(player)))
        .collect();
    let Some(view) = table.view() else {
        return local;
    };
    let mut all: Vec<_> = (0..first).map(|n| (Some(n), ELSEWHERE.into())).collect();
    let after = view.stations.iter().skip(usize::from(view.you) + 1);
    let after: usize = after.copied().map(usize::from).sum();
    let next = first + local.iter().filter(|(place, _)| place.is_some()).count();
    all.extend(local);
    all.extend((next..next + after).map(|n| (Some(n), ELSEWHERE.into())));
    all
}

const ELSEWHERE: &str = "sur un autre écran";

fn told(player: &LocalPlayer) -> String {
    match player {
        LocalPlayer::Holding {
            device,
            acceleration,
        } => {
            let device = device.name();
            let acceleration = match acceleration {
                Acceleration::Automatic => "automatique",
                Acceleration::Manual => "manuelle",
            };
            format!("{device}, accélération {acceleration}")
        }
        LocalPlayer::Phone(_) => player.controller().into(),
    }
}

fn list_players(
    mut commands: Commands,
    font: Res<GameFont>,
    players: Res<LocalPlayers>,
    table: Res<Table>,
    list: Single<(Entity, &mut Node, &mut Listed)>,
) {
    let (list, mut node, mut listed) = list.into_inner();
    if !listed.set_if_neq(Listed(everyone(&players, &table))) {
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
                let (color, line) = match place {
                    Some(place) => (
                        PLAYERS.get(*place).copied().unwrap_or(PAPER),
                        format!("{}   {controls}", place + 1),
                    ),
                    None => (PAPER, format!("{controls}, en attente d'une place")),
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
                        TextColor(INK),
                    )],
                ));
            }
        });
}
