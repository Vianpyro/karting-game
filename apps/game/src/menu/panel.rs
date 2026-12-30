//! Draws the settings, and follows the mouse on their sliders.

use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use bevy::window::PrimaryWindow;

use super::desk::{Chosen, Desk, Page, is_seen};
use crate::cardboard::{self, Kit, Supplies, Workbench};
use crate::lobby::{Build, Format, Goal, Target};
use crate::paint::{GameFont, INK};
use crate::settings::{Preset, Row, Settings, Theme};
use crate::texts::{Language, Texts};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<GameFont>()
        .init_resource::<Supplies>()
        .init_resource::<Format>()
        .add_systems(
            Update,
            (drag, show, tell).chain().after(Build).run_if(is_seen),
        );
}

/// The settings over a race, and what they were written for.
#[derive(Component, PartialEq)]
struct Panel(Page, Language, Theme, Format);

#[derive(Component)]
struct Tab(Page);

#[derive(Component)]
struct Line(Row);

/// Follows the colour of the text of its line.
#[derive(Component)]
struct Ink(Row);

#[derive(Component)]
struct Bar(Row);

#[derive(Component)]
struct Fill(Row);

#[derive(Component)]
struct Value(Row);

/// Rows in a column, on a screen that is wide enough for two.
const ROWS: usize = 9;

fn show(
    mut commands: Commands,
    desk: Res<Desk>,
    bench: Workbench,
    format: Res<Format>,
    panels: Query<(Entity, &Panel)>,
) {
    let settings = &bench.settings;
    let wanted = match *desk {
        Desk::Closed => None,
        Desk::Open(row) => Some(Panel(
            Page::of(row),
            settings.language(),
            settings.theme(),
            *format,
        )),
    };
    let shown = panels.iter().next();
    if shown.map(|(_, panel)| panel) == wanted.as_ref() {
        return;
    }
    if let Some((entity, _)) = shown {
        commands.entity(entity).despawn();
    }
    let Some(panel) = wanted else { return };
    let kit = bench.kit();
    let page = panel.0;
    let veil = Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..cardboard::whole()
    };
    let place = Node {
        width: percent(92),
        max_width: vmin(130),
        height: vmin(74),
        flex_direction: FlexDirection::Column,
        padding: UiRect::axes(vmin(4), vmin(3)),
        row_gap: vmin(2),
        border_radius: BorderRadius::all(vmin(2)),
        ..default()
    };
    let ground = kit.palette().ground;
    commands
        .spawn((
            panel,
            GlobalZIndex(1),
            veil,
            BackgroundColor(ground.with_alpha(0.6)),
        ))
        .with_children(|veil| {
            veil.spawn((place, BackgroundColor(ground)))
                .with_children(|place| {
                    sheet(&kit, place, page, *format, settings.texts());
                    place.spawn(kit.text(settings.texts().menu.keys, 2.4));
                });
        });
}

/// The tabs and a page, one above the other.
pub(crate) fn sheet(
    kit: &Kit,
    parent: &mut ChildSpawnerCommands,
    page: Page,
    format: Format,
    texts: &Texts,
) {
    let row = Node {
        column_gap: vmin(1),
        ..default()
    };
    parent.spawn(row).with_children(|tabs| {
        for tab in Page::ALL {
            let node = Node {
                padding: UiRect::axes(vmin(2.2), vmin(0.4)),
                border_radius: BorderRadius::all(vmin(1)),
                ..default()
            };
            tabs.spawn((
                Tab(tab),
                Target(Goal::Page(tab)),
                node,
                BackgroundColor(Color::NONE),
            ))
            .with_child(kit.text((texts.menu.page)(tab), 4.0));
        }
    });
    let rows = page.rows();
    let lines = match format {
        Format::Tall => rows.len(),
        Format::Square | Format::Wide => ROWS,
    };
    let (size, slider, gap) = match format {
        Format::Tall => (2.2, 7.0, 0.0),
        Format::Square => (2.2, 5.0, 0.6),
        Format::Wide => (2.6, 11.0, 2.0),
    };
    let grid = Node {
        display: Display::Grid,
        flex_grow: 1.0,
        flex_basis: vmin(0),
        grid_auto_flow: GridAutoFlow::Column,
        grid_template_rows: RepeatedGridTrack::flex(lines as u16, 1.0),
        grid_auto_columns: vec![GridTrack::flex(1.0)],
        column_gap: vmin(gap),
        padding: UiRect::axes(vmin(2.6), vmin(2.2)),
        ..default()
    };
    kit.card(parent, grid, (), |card| {
        for &row in rows {
            line(kit, card, row, (size, slider), texts);
        }
    });
}

fn line(
    kit: &Kit,
    card: &mut ChildSpawnerCommands,
    row: Row,
    (size, slider): (f32, f32),
    texts: &Texts,
) {
    let whole = Node {
        align_items: AlignItems::Center,
        column_gap: vmin(1),
        padding: UiRect::horizontal(vmin(1.2)),
        border_radius: BorderRadius::all(vmin(0.8)),
        min_width: vmin(0),
        ..default()
    };
    let name = Node {
        flex_grow: 1.0,
        flex_basis: vmin(0),
        min_width: vmin(0),
        ..default()
    };
    let bar = Node {
        width: vmin(slider),
        height: vmin(1.5),
        border_radius: BorderRadius::MAX,
        flex_shrink: 0.0,
        ..default()
    };
    let fill = Node {
        height: percent(100),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    card.spawn((
        Line(row),
        Target(Goal::Row(row)),
        whole,
        BackgroundColor(Color::NONE),
    ))
    .with_children(|line| {
        line.spawn((Ink(row), kit.text((texts.menu.row)(row), size), name));
        let mut value = Node::default();
        if row.has_slider() {
            line.spawn((Bar(row), bar, BackgroundColor(Color::NONE)))
                .with_child((Fill(row), fill, BackgroundColor(Color::NONE)));
            value.width = vmin(2.5 * size);
            value.justify_content = JustifyContent::End;
        }
        line.spawn(value).with_child((
            Ink(row),
            Value(row),
            kit.text("", size),
            TextLayout::no_wrap(),
        ));
    });
}

type Bars<'w, 's> = Query<
    'w,
    's,
    (
        &'static Bar,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
>;

fn drag(
    window: Query<&Window, With<PrimaryWindow>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    bars: Bars,
    mut held: Local<Option<Row>>,
    mut desk: ResMut<Desk>,
    mut settings: ResMut<Settings>,
) {
    let cursor = window
        .single()
        .ok()
        .and_then(Window::physical_cursor_position);
    let (Some(cursor), Some(buttons)) = (cursor, buttons) else {
        return;
    };
    let mut seen = bars.iter().filter(|(.., shown)| shown.get());
    if buttons.just_pressed(MouseButton::Left) {
        let pressed = seen
            .clone()
            .find(|(_, node, at, _)| node.contains_point(**at, cursor));
        *held = pressed.map(|(Bar(row), ..)| *row);
    } else if !buttons.pressed(MouseButton::Left) {
        *held = None;
    }
    let Some(row) = *held else { return };
    let Some((_, node, at, _)) = seen.find(|(bar, ..)| bar.0 == row) else {
        return;
    };
    if *desk != Desk::Closed {
        desk.set_if_neq(Desk::Open(row));
    }
    let mut moved = settings.clone();
    // From the centre, half the width on each side.
    if let Some(from) = node.normalize_point(*at, cursor) {
        moved.put(row, from.x + 0.5);
    }
    settings.set_if_neq(moved);
}

type Colored<'w, 's, T> = Query<'w, 's, (&'static T, &'static mut BackgroundColor)>;

type Fills<'w, 's> = Query<
    'w,
    's,
    (
        &'static Fill,
        &'static mut BackgroundColor,
        &'static mut Node,
    ),
>;
type Tabs<'w, 's> = Query<
    'w,
    's,
    (
        &'static Tab,
        &'static mut BackgroundColor,
        &'static Children,
    ),
>;

fn tell(
    chosen: Chosen,
    settings: Res<Settings>,
    mut colors: ParamSet<(Colored<Line>, Colored<Bar>, Fills, Tabs)>,
    mut inks: Query<(&Ink, &mut TextColor), Without<Tab>>,
    mut values: Query<(&Value, &mut Text)>,
    mut titles: Query<&mut TextColor, Without<Ink>>,
) {
    let on = chosen.row();
    let texts = settings.texts();
    let palette = settings.theme().palette();
    let ink = |row| if on == Some(row) { INK } else { palette.text };
    for (Line(row), mut ground) in &mut colors.p0() {
        let paper = if on == Some(*row) {
            palette.paper
        } else {
            Color::NONE
        };
        ground.set_if_neq(BackgroundColor(paper));
    }
    for (Bar(row), mut ground) in &mut colors.p1() {
        ground.set_if_neq(BackgroundColor(ink(*row).with_alpha(0.27)));
    }
    for (Fill(row), mut color, mut node) in &mut colors.p2() {
        color.set_if_neq(BackgroundColor(ink(*row)));
        let Some(share) = settings.share(*row) else {
            continue;
        };
        let width = percent(100.0 * share);
        if node.width != width {
            node.width = width;
        }
    }
    for (Tab(page), mut ground, title) in &mut colors.p3() {
        let (paper, ink) = if on.map(Page::of) == Some(*page) {
            (palette.text, palette.ground)
        } else {
            (Color::NONE, palette.text)
        };
        ground.set_if_neq(BackgroundColor(paper));
        for text in title {
            if let Ok(mut color) = titles.get_mut(*text) {
                color.set_if_neq(TextColor(ink));
            }
        }
    }
    for (Ink(row), mut color) in &mut inks {
        color.set_if_neq(TextColor(ink(*row)));
    }
    for (Value(row), mut text) in &mut values {
        let mut told = value(*row, &settings, texts);
        if on == Some(*row) && !row.has_slider() {
            told = format!("‹ {told} ›");
        }
        text.set_if_neq(Text(told));
    }
}

fn value(row: Row, settings: &Settings, texts: &Texts) -> String {
    let menu = &texts.menu;
    match row {
        Row::Language => menu.language.into(),
        Row::Theme => (menu.theme)(settings.theme()).into(),
        Row::Detail => (menu.detail)(settings.detail, settings.rays()).into(),
        Row::Headlights => (menu.headlights)(settings.headlights).into(),
        Row::Inputs => (menu.inputs)(settings.inputs).into(),
        Row::SeenSounds => (menu.seen_sounds)(settings.seen_sounds).into(),
        Row::SoundShapes => (menu.sound_shapes)(settings.sound_shapes).into(),
        Row::Previews => (menu.previews)(settings.previews).into(),
        Row::Governance => (menu.governance)(settings.governance).into(),
        Row::Items => (menu.items)(settings.items).into(),
        Row::Discord => (menu.discord)(settings.discord).into(),
        Row::Frames(moment) => (menu.rate)(settings.frames.rate(moment)),
        Row::BackgroundSound => (menu.background_sound)(settings.background_sound).into(),
        Row::Card => match &settings.card {
            Some(card) => card.name.clone(),
            None => menu.system_card.into(),
        },
        Row::Preset => (menu.preset)(Preset::of(&settings.levels)).into(),
        Row::Volume => (menu.percent)(settings.volume.percent()),
        Row::Layer(layer) => (menu.percent)(settings.levels.percent(layer)),
    }
}
