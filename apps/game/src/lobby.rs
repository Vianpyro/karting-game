use bevy::prelude::*;

use crate::Screen;
use crate::devices::{Acceleration, Device, Devices, Half};
use crate::paint::{GameFont, INK, PAPER, PLAYERS};
use crate::players::LocalPlayers;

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
            )
                .chain()
                .run_if(in_state(Screen::Lobby)),
        );
}

#[derive(Component)]
struct PlayerList;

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
                PlayerList,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: vmin(1.0),
                    min_height: vmin(16.0),
                    ..default()
                },
            ),
            text(HELP, 2.8),
        ],
    ));
    players.set_changed();
}

fn list_players(
    mut commands: Commands,
    font: Res<GameFont>,
    players: Res<LocalPlayers>,
    list: Single<Entity, With<PlayerList>>,
) {
    commands
        .entity(*list)
        .despawn_children()
        .with_children(|list| {
            for (number, player) in players.iter().enumerate() {
                let device = match player.device {
                    Device::Keyboard(Half::Left) => "clavier, moitié gauche",
                    Device::Keyboard(Half::Right) => "clavier, moitié droite",
                    Device::Gamepad(_) => "manette",
                };
                let acceleration = match player.acceleration {
                    Acceleration::Automatic => "automatique",
                    Acceleration::Manual => "manuelle",
                };
                list.spawn((
                    Node {
                        padding: UiRect::axes(vmin(2.0), vmin(0.6)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(PLAYERS[number]),
                    children![(
                        Text::new(format!(
                            "{}   {device}, accélération {acceleration}",
                            number + 1
                        )),
                        font.sized(FontSize::VMin(3.6)),
                        TextColor(INK),
                    )],
                ));
            }
        });
}
