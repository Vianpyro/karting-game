use bevy::prelude::*;
use net::station::Invitation;

use crate::Screen;
use crate::devices::{Acceleration, Device, Devices, Half};
use crate::paint::{GameFont, INK, PAPER, PLAYERS};
use crate::phones::Phones;
use crate::players::{LocalPlayer, LocalPlayers};
use crate::qr_code::qr_code;

const HELP: &str = "Clavier, moitié gauche : ZQSD ou WASD, dérapage Espace, accélération E
Clavier, moitié droite : flèches, dérapage Maj droite, accélération Ctrl droit
Manette : stick, A et B, dérapage R1, accélération Y

Entrée ou Start pour partir, Échap pour revenir ici, F11 pour le plein écran";

pub fn plugin(app: &mut App) {
    app.init_resource::<LocalPlayers>()
        .init_resource::<GameFont>()
        .add_systems(OnEnter(Screen::Lobby), show)
        .add_systems(
            Update,
            (
                join_and_start,
                list_players.run_if(resource_exists_and_changed::<LocalPlayers>),
                invite.run_if(resource_exists::<Phones>),
            )
                .chain()
                .run_if(in_state(Screen::Lobby)),
        );
}

#[derive(Component)]
struct PlayerList;

/// Where phones are invited, and what it shows now.
#[derive(Component, Default)]
struct InvitationPanel(Option<Invitation>);

pub fn join_and_start(
    devices: Devices,
    mut players: ResMut<LocalPlayers>,
    mut next: ResMut<NextState<Screen>>,
) {
    for device in devices.joining() {
        players.toggle(device);
    }
    for device in devices.changing_option() {
        players.change_acceleration(device);
    }
    if devices.starting() && players.grid().is_some() {
        next.set(Screen::Race);
    }
}

fn show(mut commands: Commands, font: Res<GameFont>, mut players: ResMut<LocalPlayers>) {
    commands.spawn((
        DespawnOnExit(Screen::Lobby),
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
    players.set_changed();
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

fn list_players(
    mut commands: Commands,
    font: Res<GameFont>,
    players: Res<LocalPlayers>,
    list: Single<(Entity, &mut Node), With<PlayerList>>,
) {
    let (list, mut node) = list.into_inner();
    // An empty list would still keep its gap.
    node.display = if players.grid().is_some() {
        Display::Flex
    } else {
        Display::None
    };
    commands
        .entity(list)
        .despawn_children()
        .with_children(|list| {
            for (number, player) in players.iter().enumerate() {
                let controls = match player {
                    LocalPlayer::Holding {
                        device,
                        acceleration,
                    } => {
                        let device = match device {
                            Device::Keyboard(Half::Left) => "clavier, moitié gauche",
                            Device::Keyboard(Half::Right) => "clavier, moitié droite",
                            Device::Gamepad(_) => "manette",
                        };
                        let acceleration = match acceleration {
                            Acceleration::Automatic => "automatique",
                            Acceleration::Manual => "manuelle",
                        };
                        format!("{device}, accélération {acceleration}")
                    }
                    LocalPlayer::Phone(_) => "téléphone".into(),
                };
                list.spawn((
                    Node {
                        padding: UiRect::axes(vmin(2.0), vmin(0.6)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(PLAYERS[number]),
                    children![(
                        Text::new(format!("{}   {controls}", number + 1)),
                        font.sized(FontSize::VMin(2.6)),
                        TextColor(INK),
                    )],
                ));
            }
        });
}
