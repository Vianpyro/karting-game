//! Draws the screen of the sound, and follows the mouse on its sliders.

use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use bevy::window::PrimaryWindow;

use super::desk::{Desk, ROWS};
use crate::paint::{GameFont, Palette};
use crate::settings::{Preset, Row, Settings, Theme};
use crate::texts::{Language, Texts};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<GameFont>()
        .add_systems(Update, (drag, show, tell).chain());
}

/// The whole screen, with the language and the theme it was written in.
#[derive(Component, PartialEq)]
struct Panel(Language, Theme);

#[derive(Component)]
struct Line(Row);

#[derive(Component)]
struct Bar(Row);

#[derive(Component)]
struct Fill(Row);

#[derive(Component)]
struct Value(Row);

const EDGE: f32 = 0.35;

fn show(
    mut commands: Commands,
    desk: Res<Desk>,
    settings: Res<Settings>,
    font: Res<GameFont>,
    panels: Query<(Entity, &Panel)>,
) {
    let wanted = match *desk {
        Desk::Closed => None,
        Desk::Open(_) => Some(Panel(settings.language(), settings.theme())),
    };
    let shown = panels.iter().next();
    if shown.map(|(_, panel)| panel) == wanted.as_ref() {
        return;
    }
    if let Some((entity, _)) = shown {
        commands.entity(entity).despawn();
    }
    if let Some(panel) = wanted {
        open(&mut commands, panel, settings.texts(), &font);
    }
}

fn open(commands: &mut Commands, panel: Panel, texts: &Texts, font: &GameFont) {
    let palette = panel.1.palette();
    let text = |words: String, size: f32| {
        (
            Text::new(words),
            font.sized(FontSize::Vh(size)),
            TextColor(palette.text),
        )
    };
    let veil = palette.ground.with_alpha(0.6);
    let whole = Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: percent(100),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    };
    let sheet = Node {
        flex_direction: FlexDirection::Column,
        padding: UiRect::axes(vh(4), vh(3)),
        row_gap: vh(0.6),
        border: UiRect::all(vh(EDGE)),
        border_radius: BorderRadius::all(vh(2)),
        ..default()
    };
    commands
        .spawn((panel, GlobalZIndex(1), whole, BackgroundColor(veil)))
        .with_children(|whole| {
            whole
                .spawn((
                    sheet,
                    BackgroundColor(palette.ground),
                    BorderColor::all(palette.text),
                ))
                .with_children(|sheet| {
                    sheet.spawn(text(texts.sound.title.into(), 4.4));
                    for row in ROWS {
                        line(sheet, row, palette, |size| {
                            (
                                text((texts.sound.row)(row).into(), size),
                                text(String::new(), size),
                            )
                        });
                    }
                    sheet.spawn(text(texts.sound.keys.into(), 2.0));
                });
        });
}

fn line<T: Bundle>(
    sheet: &mut ChildSpawnerCommands,
    row: Row,
    palette: Palette,
    texts: impl Fn(f32) -> (T, T),
) {
    let (name, value) = texts(2.6);
    let place = |width| Node {
        width: vh(width),
        ..default()
    };
    let bar = Node {
        width: vh(36),
        height: vh(2.4),
        border: UiRect::all(vh(EDGE)),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    let fill = Node {
        height: percent(100),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    let whole = Node {
        align_items: AlignItems::Center,
        column_gap: vh(2),
        padding: UiRect::axes(vh(1.5), vh(0.5)),
        border_radius: BorderRadius::all(vh(1)),
        ..default()
    };
    sheet
        .spawn((Line(row), whole, BackgroundColor(Color::NONE)))
        .with_children(|line| {
            line.spawn(place(34.0)).with_child(name);
            // A preset has no slider, only its name to press.
            if row == Row::Preset {
                line.spawn((Bar(row), place(50.0)))
                    .with_child((Value(row), value));
                return;
            }
            line.spawn((Bar(row), bar, BorderColor::all(palette.text)))
                .with_child((Fill(row), fill, BackgroundColor(palette.text)));
            line.spawn(place(12.0)).with_child((Value(row), value));
        });
}

fn drag(
    window: Single<&Window, With<PrimaryWindow>>,
    buttons: Res<ButtonInput<MouseButton>>,
    bars: Query<(&Bar, &ComputedNode, &UiGlobalTransform)>,
    mut held: Local<Option<Row>>,
    mut desk: ResMut<Desk>,
    mut settings: ResMut<Settings>,
) {
    let Some(cursor) = window.physical_cursor_position() else {
        return;
    };
    let begins = buttons.just_pressed(MouseButton::Left);
    if begins {
        let pressed = bars
            .iter()
            .find(|(_, node, at)| node.contains_point(**at, cursor));
        *held = pressed.map(|(Bar(row), ..)| *row);
    } else if !buttons.pressed(MouseButton::Left) {
        *held = None;
    }
    let Some(row) = *held else { return };
    let Some((_, node, at)) = bars.iter().find(|(bar, ..)| bar.0 == row) else {
        return;
    };
    desk.set_if_neq(Desk::Open(row));
    let mut moved = settings.clone();
    if row != Row::Preset {
        // From the centre, half the width on each side.
        if let Some(from) = node.normalize_point(*at, cursor) {
            moved.put(row, from.x + 0.5);
        }
    } else if begins {
        moved.turn(row, 1);
    }
    settings.set_if_neq(moved);
}

fn tell(
    desk: Res<Desk>,
    settings: Res<Settings>,
    mut lines: Query<(&Line, &mut BackgroundColor)>,
    mut fills: Query<(&Fill, &mut Node)>,
    mut values: Query<(&Value, &mut Text)>,
) {
    let texts = settings.texts();
    for (Line(row), mut ground) in &mut lines {
        let is_chosen = *desk == Desk::Open(*row);
        let alpha = if is_chosen { 0.16 } else { 0.0 };
        let colour = settings.theme().palette().text.with_alpha(alpha);
        ground.set_if_neq(BackgroundColor(colour));
    }
    for (Fill(row), mut node) in &mut fills {
        let share = match row {
            Row::Preset => continue,
            Row::Volume => settings.volume.share(),
            Row::Layer(layer) => settings.levels.share(*layer),
        };
        let width = percent(100.0 * share);
        if node.width != width {
            node.width = width;
        }
    }
    for (Value(row), mut text) in &mut values {
        let value = match row {
            Row::Preset => (texts.sound.preset)(Preset::of(&settings.levels)).into(),
            Row::Volume => (texts.sound.percent)(settings.volume.percent()),
            Row::Layer(layer) => (texts.sound.percent)(settings.levels.percent(*layer)),
        };
        text.set_if_neq(Text(value));
    }
}
