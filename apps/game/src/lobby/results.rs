//! How the race that has just ended went, over the preview of the first tile.

use bevy::prelude::*;
use sim::{KartId, Race};

use super::front::Goal;
use super::hands::Target;
use super::people::badge;
use super::{Format, Front, Tile, shown};
use crate::Screen;
use crate::cardboard::{Kit, Workbench, whole};
use crate::hud::minutes;
use crate::paint::{INK, PLAYERS};
use crate::race::{Driving, End};
use crate::spectate::Coverage;
use crate::table::Table;
use crate::texts::Texts;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        OnExit(Screen::Race),
        keep.before(End)
            .run_if(resource_exists::<Driving>.and_then(resource_exists::<Coverage>)),
    )
    .add_systems(OnEnter(Screen::Race), |mut commands: Commands| {
        commands.remove_resource::<Results>();
    });
}

/// Until a player puts them away, or another race starts. The winner comes first.
#[derive(Clone, Debug, PartialEq, Resource)]
pub(crate) struct Results(Vec<Entry>);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
    kart: KartId,
    driver: Driver,
    /// None for whoever had not finished.
    time: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Driver {
    /// A player of this screen.
    Here,
    Elsewhere,
}

impl Results {
    fn of(race: &Race, here: impl Fn(KartId) -> bool) -> Self {
        let entry = |kart| Entry {
            kart,
            driver: if here(kart) {
                Driver::Here
            } else {
                Driver::Elsewhere
            },
            time: race.kart(kart).and_then(|kart| race.time_of(kart)),
        };
        Self(race.ranking().into_iter().map(entry).collect())
    }

    fn has_someone_here(&self) -> bool {
        let mut finished = self.0.iter().filter(|entry| entry.time.is_some());
        finished.any(|entry| entry.driver == Driver::Here)
    }
}

/// The menu opens on them, once somebody here has finished or the race is over.
fn keep(
    mut commands: Commands,
    driving: Res<Driving>,
    coverage: Res<Coverage>,
    mut front: ResMut<Front>,
) {
    if driving.id().is_none() {
        return;
    }
    let race = driving.race();
    let here = driving.views();
    let results = Results::of(race, |kart| here.contains(&kart.index()));
    if results.has_someone_here() || coverage.over_since(race).is_some() {
        commands.insert_resource(results);
        *front = Front::default();
    }
}

/// Where the results are, and those that are written there.
#[derive(Component, Default)]
#[require(Visibility::Hidden)]
pub(super) struct Board(Option<Results>);

/// What is on the first tile besides them. Hidden where they are over it, and nothing changes the race
/// that is drawn.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
#[require(Visibility)]
pub(super) enum Beside {
    Title,
    Karts,
    Races,
}

struct Look {
    /// Below the title, unless it is covered.
    top: f32,
    bottom: f32,
    /// Across, then down.
    align: (JustifyContent, AlignItems),
    text: f32,
    line: f32,
    /// How many lines are above each other.
    lines: usize,
    covers: &'static [Beside],
}

impl Look {
    fn of(format: Format) -> Self {
        match format {
            Format::Wide => Self {
                top: 9.4,
                bottom: 7.2,
                align: (JustifyContent::End, AlignItems::End),
                text: 2.7,
                line: 3.7,
                lines: 5,
                covers: &[],
            },
            Format::Square => Self {
                top: 5.7,
                bottom: 7.2,
                align: (JustifyContent::End, AlignItems::End),
                text: 1.9,
                line: 2.6,
                lines: 5,
                covers: &[Beside::Races],
            },
            // The hole may be hardly higher than this.
            Format::Tall => Self {
                top: 0.0,
                bottom: 0.0,
                align: (JustifyContent::Center, AlignItems::Center),
                text: 1.8,
                line: 2.6,
                lines: 4,
                covers: &[Beside::Title, Beside::Karts, Beside::Races],
            },
        }
    }
}

/// They give way to what a player looks for below them, and to the draw.
pub(super) fn are_seen(
    results: Option<&Results>,
    front: &Front,
    format: Format,
    table: &Table,
) -> bool {
    let covers = Look::of(format).covers;
    let counts = table
        .view()
        .is_some_and(|view| view.wait.seconds().is_some());
    results.is_some()
        && !table.is_drawn()
        && !(counts && covers.contains(&Beside::Title))
        && !(*front == Front::Tiles(Tile::Races) && covers.contains(&Beside::Races))
}

pub(super) fn spawn(hole: &mut ChildSpawnerCommands, format: Format) {
    let look = Look::of(format);
    let place = Node {
        top: vmin(look.top),
        bottom: vmin(look.bottom),
        right: vmin(1.2),
        left: vmin(1.2),
        justify_content: look.align.0,
        align_items: look.align.1,
        ..whole()
    };
    hole.spawn((Board::default(), place, ZIndex(1)));
}

pub(super) fn post(
    mut commands: Commands,
    results: Option<Res<Results>>,
    (front, format, table): (Res<Front>, Res<Format>, Res<Table>),
    bench: Workbench,
    mut boards: Query<(Entity, &mut Board, &mut Visibility)>,
    mut others: Query<(&Beside, &mut Visibility), Without<Board>>,
) {
    let results = results.as_deref();
    let is_seen = are_seen(results, &front, *format, &table);
    let hidden = match is_seen {
        true => Look::of(*format).covers,
        false if table.is_drawn() => &[Beside::Karts, Beside::Races],
        false => &[],
    };
    for (other, mut visibility) in &mut others {
        visibility.set_if_neq(shown(!hidden.contains(other)));
    }
    for (id, mut board, mut visibility) in &mut boards {
        visibility.set_if_neq(shown(is_seen));
        if board.0.as_ref() == results {
            continue;
        }
        board.0 = results.cloned();
        let mut place = commands.entity(id);
        place.despawn_children();
        if let Some(Results(entries)) = results {
            let (kit, look) = (bench.kit(), Look::of(*format));
            let texts = bench.settings.texts();
            place.with_children(|place| sheet(&kit, place, &look, entries, texts));
        }
    }
}

fn sheet(
    kit: &Kit,
    place: &mut ChildSpawnerCommands,
    look: &Look,
    entries: &[Entry],
    texts: &Texts,
) {
    let paper = Node {
        padding: UiRect::all(vmin(0.7)),
        column_gap: vmin(0.6),
        border_radius: BorderRadius::all(vmin(1)),
        ..default()
    };
    let color = BackgroundColor(kit.palette().paper);
    place
        .spawn((paper, color, Target(Goal::Results)))
        .with_children(|paper| {
            for (n, entries) in entries.chunks(look.lines).enumerate() {
                let column = Node {
                    flex_direction: FlexDirection::Column,
                    ..default()
                };
                paper.spawn(column).with_children(|column| {
                    for (at, entry) in entries.iter().enumerate() {
                        let place = (texts.ordinal)(n * look.lines + at + 1);
                        line(kit, column, look, place, entry);
                    }
                });
            }
        });
}

fn line(kit: &Kit, column: &mut ChildSpawnerCommands, look: &Look, place: String, entry: &Entry) {
    let row = Node {
        height: vmin(look.line),
        align_items: AlignItems::Center,
        column_gap: vmin(0.6),
        padding: UiRect::axes(vmin(0.7), vmin(0)),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    let own = PLAYERS[entry.kart.index()].with_alpha(0.35);
    let back = match entry.driver {
        Driver::Here => own,
        Driver::Elsewhere => Color::NONE,
    };
    let wide = |letters: f32| Node {
        width: vmin(letters * look.text),
        justify_content: JustifyContent::End,
        ..default()
    };
    let time = entry.time.map_or("–".into(), |time| minutes(time, 2));
    column
        .spawn((row, BackgroundColor(back)))
        .with_children(|row| {
            let text = |words| (kit.ink(words, look.text, INK), TextLayout::no_wrap());
            row.spawn(wide(1.65)).with_child(text(place));
            // A white one would be lost on the paper.
            badge(kit, row, Some(entry.kart.index()), look.line * 0.86)
                .insert(BorderColor::all(INK.with_alpha(0.35)));
            row.spawn(wide(3.4)).with_child(text(time));
        });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(super) mod tests {
    use sim::GridSize;

    use super::*;

    /// A full grid, with players here in the first places and the last one still on the road.
    pub(crate) fn longest() -> Results {
        let karts = GridSize::FULL.karts();
        let entries = karts.enumerate().map(|(n, kart)| Entry {
            kart,
            driver: if n < 2 {
                Driver::Here
            } else {
                Driver::Elsewhere
            },
            time: (n < 9).then_some(188.88 + n as f32),
        });
        Results(entries.collect())
    }
}
