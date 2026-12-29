//! The map and the standings, in the cells without a view and in the views.

use bevy::prelude::*;
use input::Button;
use sim::KartId;

use crate::Screen;
use crate::chart::{self, Map};
use crate::direct::Direct;
use crate::hud::minutes;
use crate::layout::{MapPlace, boards, cells};
use crate::paint::{GameFont, INK, PAPER, PLAYERS};
use crate::players::Looking;
use crate::race::{Driving, Show};
use crate::settings::Settings;
use crate::spectate::Picture;
use crate::texts::Texts;
use crate::views::{self, View};

/// Behind what a player looks at over the road.
const BACK: Color = Color::srgba(0.13, 0.12, 0.2, 0.9);
const OWN: Color = Color::srgba(0.98, 0.96, 0.9, 0.12);
/// Of the longest side of the map.
const DOT: f32 = 0.1;

pub fn plugin(app: &mut App) {
    app.init_resource::<GameFont>()
        .init_resource::<Settings>()
        .add_systems(
            OnEnter(Screen::Race),
            spawn
                .in_set(Show)
                .after(views::spawn)
                .run_if(resource_exists::<Map>),
        )
        .add_systems(
            Update,
            (reveal, rank, move_dots.run_if(resource_exists::<Map>))
                .run_if(resource_exists::<Driving>),
        );
}

/// Draws the cells without a view.
#[derive(Component)]
pub(crate) struct Boards;

/// Shows while the player of this view holds the button.
#[derive(Component)]
struct Held(Entity);

#[derive(Component)]
struct Dot {
    kart: KartId,
    is_own: bool,
}

/// Belongs to one line of the standings, the first being 0.
#[derive(Component)]
struct Line(usize);

#[derive(Component)]
enum Part {
    /// Lit when it is about the kart of this view.
    Whole(Option<KartId>),
    Chip,
    Number,
    Time,
}

/// Draws maps and standings of one size.
struct Painter<'a> {
    font: &'a GameFont,
    texts: &'a Texts,
    map: &'a Map,
    karts: Vec<KartId>,
    /// In hundredths of the height of what the camera draws on.
    unit: f32,
    /// The player who looks, when it is not everyone.
    own: Option<KartId>,
}

impl Painter<'_> {
    fn vh(&self, units: f32) -> Val {
        vh(units * self.unit)
    }

    fn text(&self, units: f32, color: Color, words: impl Into<String>) -> impl Bundle {
        (
            Text::new(words),
            self.font.sized(FontSize::Vh(units * self.unit)),
            TextColor(color),
        )
    }

    fn map(&self, parent: &mut ChildSpawnerCommands, side: f32) {
        let shape = self.map.chart.shape() * side;
        let whole = Node {
            width: self.vh(shape.x),
            height: self.vh(shape.y),
            flex_shrink: 0.0,
            ..default()
        };
        parent
            .spawn((whole, ImageNode::new(self.map.picture.clone())))
            .with_children(|map| {
                for kart in &self.karts {
                    let is_own = self.own == Some(*kart);
                    let size = DOT * side * if is_own { 1.4 } else { 1.0 };
                    map.spawn((
                        Dot {
                            kart: *kart,
                            is_own,
                        },
                        ZIndex::default(),
                        Node {
                            position_type: PositionType::Absolute,
                            width: self.vh(size),
                            height: self.vh(size),
                            margin: UiRect {
                                left: self.vh(-size / 2.0),
                                top: self.vh(-size / 2.0),
                                ..default()
                            },
                            border: UiRect::all(self.vh(size * 0.08)),
                            border_radius: BorderRadius::MAX,
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BorderColor::all(INK),
                        BackgroundColor(PLAYERS[kart.index()]),
                        children![self.text(size * 0.68, INK, (kart.index() + 1).to_string())],
                    ));
                }
            });
    }

    fn standings(&self, parent: &mut ChildSpawnerCommands, line: f32) {
        let list = Node {
            flex_direction: FlexDirection::Column,
            row_gap: self.vh(line * 0.15),
            ..default()
        };
        parent.spawn(list).with_children(|list| {
            for place in 0..self.karts.len() {
                list.spawn((
                    Line(place),
                    Part::Whole(self.own),
                    BackgroundColor(Color::NONE),
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: self.vh(line * 0.4),
                        padding: UiRect::axes(self.vh(line * 0.4), Val::ZERO),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    children![
                        (
                            self.text(line * 0.75, PAPER, (self.texts.ordinal)(place + 1)),
                            Node {
                                width: self.vh(line * 1.8),
                                ..default()
                            },
                        ),
                        (
                            Line(place),
                            Part::Chip,
                            BackgroundColor(Color::NONE),
                            Node {
                                width: self.vh(line * 1.5),
                                justify_content: JustifyContent::Center,
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            children![(Line(place), Part::Number, self.text(line * 0.75, INK, ""))],
                        ),
                        (Line(place), Part::Time, self.text(line * 0.75, PAPER, "")),
                    ],
                ));
            }
        });
    }
}

fn spawn(
    mut commands: Commands,
    font: Res<GameFont>,
    settings: Res<Settings>,
    driving: Res<Driving>,
    map: Res<Map>,
    views: Query<(Entity, &View), Added<View>>,
) {
    let race = driving.race();
    let players = views.iter().count();
    let mut painter = Painter {
        font: &font,
        texts: settings.texts(),
        map: &map,
        karts: race.grid().karts().collect(),
        unit: 1.0 / cells(players).y as f32,
        own: None,
    };
    let mut screen = None;
    for (at, board) in boards(players) {
        let screen = *screen.get_or_insert_with(|| {
            let above = Camera {
                order: players as isize,
                ..default()
            };
            let camera = (Boards, Camera2d, Msaa::Off, Direct, above);
            commands.spawn((DespawnOnExit(Screen::Race), camera)).id()
        });
        let share = |at: u32, count: u32| percent(100.0 * at as f32 / count as f32);
        let grid = cells(players);
        let cell = Node {
            position_type: PositionType::Absolute,
            left: share(at.x, grid.x),
            top: share(at.y, grid.y),
            width: share(1, grid.x),
            height: share(1, grid.y),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            column_gap: painter.vh(6.0),
            overflow: Overflow::clip(),
            ..default()
        };
        commands
            .spawn((
                DespawnOnExit(Screen::Race),
                UiTargetCamera(screen),
                cell,
                BackgroundColor(INK),
            ))
            .with_children(|cell| {
                if board.has_map() {
                    painter.map(cell, 88.0);
                }
                if board.has_standings() {
                    painter.standings(cell, 7.5);
                }
            });
    }

    painter.unit = 1.0;
    let place = MapPlace::of(players);
    for (camera, view) in &views {
        painter.own = Some(view.kart);
        let corner = |display| Node {
            display,
            position_type: PositionType::Absolute,
            right: vh(2.0),
            bottom: vh(2.0),
            ..default()
        };
        let within = (DespawnOnExit(Screen::Race), UiTargetCamera(camera));
        match place {
            MapPlace::Corner => {
                let mut map = commands.spawn((within, corner(Display::Flex)));
                map.with_children(|map| painter.map(map, 26.0));
            }
            // Views are small when there is no room for a map outside them.
            MapPlace::Button => {
                let mut map = commands.spawn((within, Held(camera), corner(Display::None)));
                map.with_children(|map| painter.map(map, 40.0));
            }
            MapPlace::Board => {}
        }
        let panel = Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            left: vh(2.0),
            top: vh(13.0),
            padding: UiRect::all(vh(2.0)),
            border_radius: BorderRadius::all(vh(3.0)),
            ..default()
        };
        commands
            .spawn((
                DespawnOnExit(Screen::Race),
                Held(camera),
                UiTargetCamera(camera),
                panel,
                BackgroundColor(BACK),
            ))
            .with_children(|panel| painter.standings(panel, 5.5));
    }
}

fn reveal(
    driving: Res<Driving>,
    looking: Looking,
    picture: Option<Res<Picture>>,
    views: Query<&View>,
    mut panels: Query<(&Held, &mut Node)>,
) {
    let mut karts = driving.race().karts();
    let is_over = karts.all(|(_, kart)| kart.finished().is_some());
    for (held, mut node) in &mut panels {
        let view = views.get(held.0);
        let button = match picture.as_deref() {
            // Nothing is left to watch but the results.
            Some(Picture::Whole) if is_over => Button::Down,
            Some(Picture::Whole) => looking.anyone(),
            _ => view.map_or(Button::Up, |view| looking.standings(view.rank)),
        };
        let display = match button {
            Button::Up => Display::None,
            Button::Down => Display::Flex,
        };
        if node.display != display {
            node.display = display;
        }
    }
}

fn rank(
    driving: Res<Driving>,
    mut texts: Query<(&Line, &Part, &mut Text)>,
    mut backs: Query<(&Line, &Part, &mut BackgroundColor)>,
) {
    let race = driving.race();
    let ranking = race.ranking();
    for (line, part, mut text) in &mut texts {
        let Some(id) = ranking.get(line.0) else {
            continue;
        };
        let written = match part {
            Part::Number => (id.index() + 1).to_string(),
            Part::Time => {
                let time = race.kart(*id).and_then(|kart| race.time_of(kart));
                time.map_or_else(String::new, |time| minutes(time, 2))
            }
            Part::Whole(_) | Part::Chip => continue,
        };
        if text.0 != written {
            text.0 = written;
        }
    }
    for (line, part, mut back) in &mut backs {
        let Some(id) = ranking.get(line.0) else {
            continue;
        };
        let color = match part {
            Part::Whole(own) if *own == Some(*id) => OWN,
            Part::Whole(_) => Color::NONE,
            Part::Chip => PLAYERS[id.index()],
            Part::Number | Part::Time => continue,
        };
        back.set_if_neq(color.into());
    }
}

fn move_dots(
    driving: Res<Driving>,
    map: Res<Map>,
    fixed: Res<Time<Fixed>>,
    mut dots: Query<(&Dot, &mut Node, &mut ZIndex)>,
) {
    let karts = driving.between(fixed.overstep_fraction());
    let track = driving.race().track();
    let ranking = driving.race().ranking();
    for (dot, mut node, mut height) in &mut dots {
        let Some((_, kart, body)) = karts.iter().find(|(id, ..)| *id == dot.kart) else {
            continue;
        };
        let spot = kart.progress().spot();
        let at = 100.0 * map.chart.at(chart::shown(track, spot, body.position));
        (node.left, node.top) = (percent(at.x), percent(at.y));
        // Those ahead cover the others, and the player who looks covers everyone.
        let behind = ranking.iter().take_while(|id| **id != dot.kart).count();
        let above = if dot.is_own { 1 } else { -(behind as i32) };
        height.set_if_neq(ZIndex(above));
    }
}
