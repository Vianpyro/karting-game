//! What the driver of each view is asking for, for those who want to show it.

use bevy::prelude::*;
use input::{Button, DriveInput, Pedal};

use crate::Screen;
use crate::paint::{GameFont, INK, PAPER};
use crate::race::{Driving, Inputs, Show, input_of};
use crate::settings::{InputDisplay, Settings};
use crate::texts::Texts;
use crate::views::{self, View};

/// Behind what is not held, dark enough to be read over any road.
const RESTING: Color = Color::srgba(0.13, 0.12, 0.2, 0.6);
/// How far the marker goes from the middle, in percent of the bar.
const REACH: f32 = 45.0;

pub fn plugin(app: &mut App) {
    app.init_resource::<GameFont>()
        .init_resource::<Settings>()
        .add_systems(
            OnEnter(Screen::Race),
            spawn.in_set(Show).after(views::spawn),
        )
        .add_systems(
            Update,
            (show, light, steer).run_if(resource_exists::<Driving>),
        );
}

#[derive(Component)]
struct Panel;

/// The view whose driver is shown.
#[derive(Clone, Copy, Component)]
struct Of(Entity);

#[derive(Component)]
struct Marker;

#[derive(Clone, Copy, Component)]
enum Control {
    Drift,
    Brake,
    Accelerate,
}

impl Control {
    fn is_held(self, input: DriveInput) -> bool {
        match self {
            Self::Drift => input.drift == Button::Down,
            Self::Brake => input.pedal == Pedal::Brake,
            Self::Accelerate => input.pedal == Pedal::Accelerate,
        }
    }
}

fn name(control: Control, texts: &Texts) -> &'static str {
    match control {
        Control::Drift => texts.drift,
        Control::Brake => texts.brake,
        Control::Accelerate => texts.accelerate,
    }
}

fn spawn(
    mut commands: Commands,
    font: Res<GameFont>,
    settings: Res<Settings>,
    views: Query<Entity, Added<View>>,
) {
    let texts = settings.texts();
    for camera in &views {
        let of = Of(camera);
        let light = |control| {
            (
                control,
                of,
                Node {
                    padding: UiRect::axes(vh(1.6), vh(0.3)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(RESTING),
                children![(
                    Text::new(name(control, texts)),
                    font.sized(FontSize::Vh(2.6)),
                    TextColor(PAPER),
                )],
            )
        };
        commands.spawn((
            DespawnOnExit(Screen::Race),
            Panel,
            UiTargetCamera(camera),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                bottom: vh(3.0),
                width: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: vh(1.0),
                ..default()
            },
            children![
                (
                    Node {
                        width: vh(36.0),
                        height: vh(1.8),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(RESTING),
                    children![(
                        Marker,
                        of,
                        Node {
                            position_type: PositionType::Absolute,
                            width: percent(10),
                            height: percent(100),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(PAPER),
                    )],
                ),
                (
                    Node {
                        column_gap: vh(1.0),
                        ..default()
                    },
                    children![
                        light(Control::Drift),
                        light(Control::Brake),
                        light(Control::Accelerate),
                    ],
                ),
            ],
        ));
    }
}

fn show(settings: Res<Settings>, mut panels: Query<&mut Node, With<Panel>>) {
    let display = match settings.inputs {
        InputDisplay::Shown => Display::Flex,
        InputDisplay::Hidden => Display::None,
    };
    for mut node in &mut panels {
        if node.display != display {
            node.display = display;
        }
    }
}

fn light(
    driving: Res<Driving>,
    inputs: Res<Inputs>,
    views: Query<&View>,
    mut lights: Query<(&Control, &Of, &mut BackgroundColor, &Children)>,
    mut words: Query<&mut TextColor>,
) {
    for (control, of, mut background, children) in &mut lights {
        let Ok(view) = views.get(of.0) else { continue };
        let (behind, ink) = if control.is_held(input_of(&driving, &inputs, view.shown())) {
            (PAPER, INK)
        } else {
            (RESTING, PAPER)
        };
        background.set_if_neq(behind.into());
        let mut words = words.iter_many_mut(children);
        while let Some(Ok(mut color)) = words.fetch_next() {
            color.set_if_neq(ink.into());
        }
    }
}

fn steer(
    driving: Res<Driving>,
    inputs: Res<Inputs>,
    views: Query<&View>,
    mut markers: Query<(&Of, &mut Node), With<Marker>>,
) {
    for (of, mut node) in &mut markers {
        let Ok(view) = views.get(of.0) else { continue };
        let steer = input_of(&driving, &inputs, view.shown()).steer.get();
        let left = percent(REACH * (1.0 + steer));
        if node.left != left {
            node.left = left;
        }
    }
}
