//! The tracks of the next race, below the preview of the first tile, and who wants each one.

use bevy::prelude::*;
use sim::Stance;

use super::draw::Chance;
use super::front::{BAND, Goal, Way, opened};
use super::hands::Target;
use super::people::{People, badge};
use super::steps::{lines, share};
use super::{Format, Place, Tile, shown};
use crate::cardboard::{self, Drawing, Kit, Marked, Workbench};
use crate::choice::Offer;
use crate::texts::Language;

const READY: Goal = Goal::Tile(Tile::Ready);
/// The names of the tracks and their maps, at least.
const BAND_HEIGHT: f32 = 14.0;
/// Badges of more voters than this are smaller.
const MANY: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    /// By its place in the catalogue.
    Cup(usize),
    /// For whoever is ready without a vote.
    Ready,
}

/// What is only there at times.
#[derive(Clone, Copy, Component)]
pub(super) enum Part {
    /// Some of the cups, seen together.
    Leaf(usize),
    /// Around the cup that is aimed at.
    Frame(usize),
    /// The cell for those who do not vote.
    Ready,
    /// Goes to the cups on this side.
    Turn(Way),
}

/// The badges of those who want a cell.
#[derive(Component)]
pub(super) struct Voters {
    cell: Cell,
    size: f32,
    /// Their numbers.
    shown: Vec<usize>,
}

struct Look {
    name: f32,
    /// Those of a longer name are on two lines.
    letters: usize,
    /// Of a name.
    lines: f32,
    badge: f32,
    /// The room of the names, maps and badges of all the tracks.
    height: f32,
    grid: Node,
}

impl Look {
    fn of(format: Format) -> Self {
        let track = || {
            GridTrack::minmax(
                MinTrackSizingFunction::Px(0.0),
                MaxTrackSizingFunction::Fraction(1.0),
            )
        };
        let line = Node {
            grid_auto_flow: GridAutoFlow::Column,
            grid_auto_columns: vec![track()],
            grid_template_rows: vec![RepeatedGridTrack::minmax(
                1,
                MinTrackSizingFunction::Px(0.0),
                MaxTrackSizingFunction::Fraction(1.0),
            )],
            ..default()
        };
        let pairs = Node {
            grid_template_columns: vec![track().into(), track().into()],
            grid_auto_rows: vec![track()],
            ..default()
        };
        let (name, letters, lines, badge, height, grid) = match format {
            Format::Wide => (2.2, 13, 2.0, 3.8, BAND_HEIGHT, line),
            Format::Square => (2.2, 13, 2.0, 3.0, 2.0 * BAND_HEIGHT, pairs),
            Format::Tall => (1.9, 11, 2.0, 2.8, BAND_HEIGHT, line),
        };
        Self {
            name,
            letters,
            lines,
            badge,
            height,
            grid: Node {
                display: Display::Grid,
                column_gap: vmin(1.4),
                row_gap: vmin(1.2),
                ..grid
            },
        }
    }
}

pub(super) fn spawn(
    kit: &Kit,
    card: &mut ChildSpawnerCommands,
    format: Format,
    offer: &Offer,
    language: Language,
) {
    let look = Look::of(format);
    let cups: Vec<_> = offer.cups().collect();
    // The hole above gives way first, so that the names are never drawn over it.
    let place = Node {
        margin: UiRect::top(vmin(2.2)),
        min_height: vmin(look.height),
        ..share()
    };
    card.spawn(place).with_children(|place| {
        for leaf in 0..cups.len().div_ceil(BAND) {
            let (held, sides) = opened(leaf, cups.len(), BAND);
            let node = Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..look.grid.clone()
            };
            let part = (Part::Leaf(leaf), Visibility::Hidden);
            place.spawn((node, part)).with_children(|cells| {
                for at in held.clone() {
                    let name = language.of(&cups[at].name);
                    let map = Drawing::Whole(&cups[at].first().id);
                    cell(kit, cells, &look, Cell::Cup(at), name, Some(map));
                }
                // The cups of the last leaf are as wide as the others.
                if sides.is_some() {
                    (held.len()..BAND).for_each(|_| {
                        cells.spawn(Node::default());
                    });
                }
                let name = language.texts().lobby.abstain;
                cell(kit, cells, &look, Cell::Ready, name, None);
            });
        }
    });
}

fn cell(
    kit: &Kit,
    cells: &mut ChildSpawnerCommands,
    look: &Look,
    cell: Cell,
    name: &str,
    map: Option<Drawing>,
) {
    let node = Node {
        flex_direction: FlexDirection::Column,
        row_gap: vmin(0.5),
        min_width: vmin(0),
        min_height: vmin(0),
        ..default()
    };
    let mut place = match cell {
        Cell::Cup(at) => cells.spawn((node, Target(Goal::Cup(at)))),
        Cell::Ready => cells.spawn((node, Target(READY), Part::Ready, Visibility::Hidden)),
    };
    let title = Node {
        align_items: AlignItems::End,
        justify_content: JustifyContent::Center,
        height: vmin(look.lines * look.name * 1.2),
        flex_shrink: 0.0,
        ..default()
    };
    let badges = Node {
        flex_wrap: FlexWrap::Wrap,
        align_content: AlignContent::End,
        align_items: AlignItems::End,
        justify_content: JustifyContent::Center,
        column_gap: vmin(0.2),
        padding: UiRect::all(vmin(0.5)),
        ..cardboard::whole()
    };
    let voters = Voters {
        cell,
        size: look.badge,
        shown: Vec::new(),
    };
    place.with_children(|place| {
        place.spawn(title).with_child((
            kit.text(lines(name, look.letters), look.name),
            TextLayout::new(Justify::Center, LineBreak::NoWrap),
        ));
        kit.hole(place, share(), map, (), |hole| {
            match cell {
                Cell::Cup(at) => {
                    let [aimed, lit] = [kit.palette().paper, kit.palette().mark];
                    hole.spawn((frame(aimed), Part::Frame(at), Visibility::Hidden));
                    hole.spawn((frame(lit), Chance::Cup(at), Visibility::Hidden));
                }
                Cell::Ready => kit.mark(hole, &[READY], Marked::Hole),
            }
            hole.spawn((voters, badges));
        });
    });
}

fn frame(color: Color) -> impl Bundle {
    let node = Node {
        left: vmin(-0.6),
        right: vmin(-0.6),
        top: vmin(-0.6),
        bottom: vmin(-0.6),
        border: UiRect::all(vmin(0.7)),
        border_radius: BorderRadius::all(vmin(1.3)),
        ..cardboard::whole()
    };
    (node, BorderColor::all(color))
}

/// On both sides of the preview, when there are more cups than the band holds.
pub(super) fn turns(kit: &Kit, hole: &mut ChildSpawnerCommands, offer: &Offer) {
    if opened(0, offer.cups().count(), BAND).1.is_none() {
        return;
    }
    for (way, label) in [(Way::Left, "‹"), (Way::Right, "›")] {
        let mut node = Node {
            align_items: AlignItems::Center,
            width: auto(),
            ..cardboard::whole()
        };
        match way {
            Way::Left => (node.left, node.right) = (vmin(1.2), auto()),
            _ => (node.left, node.right) = (auto(), vmin(1.2)),
        }
        hole.spawn(node).with_children(|side| {
            let part = (Part::Turn(way), Visibility::Hidden);
            kit.button(side, label, Goal::Leaf(way), part);
        });
    }
}

pub(super) fn tell(place: Place, mut parts: Query<(&Part, &mut Visibility, &mut Node)>) {
    let aimed = place.offer.chosen();
    let (_, sides) = opened(aimed / BAND, place.offer.cups().count(), BAND);
    let [left, right] = sides.unwrap_or_default();
    let votes = place.votes();
    for (part, mut visibility, mut node) in &mut parts {
        visibility.set_if_neq(shown(match part {
            Part::Leaf(leaf) => *leaf == aimed / BAND,
            Part::Frame(cup) => *cup == aimed,
            Part::Turn(Way::Left) => left,
            Part::Turn(_) => right,
            Part::Ready => {
                // The cups take its room.
                let display = if votes { Display::Flex } else { Display::None };
                if node.display != display {
                    node.display = display;
                }
                votes
            }
        }));
    }
}

pub(super) fn pin(
    mut commands: Commands,
    people: People,
    offer: Res<Offer>,
    bench: Workbench,
    mut cells: Query<(Entity, &mut Voters)>,
) {
    let stances = people.stances();
    let cups: Vec<_> = offer.cups().map(|cup| &cup.id).collect();
    for (id, mut voters) in &mut cells {
        let wanted = |stance: &Stance| match (voters.cell, stance) {
            (Cell::Cup(at), Stance::Voted(cup)) => cups[at] == cup,
            (Cell::Ready, Stance::Ready) => true,
            _ => false,
        };
        let now = stances.iter().filter(|(_, stance)| wanted(stance));
        let now: Vec<_> = now.map(|(place, _)| *place).collect();
        if voters.shown == now {
            continue;
        }
        let kit = bench.kit();
        // Many badges shrink, so that they stay in their hole.
        let size = if now.len() > MANY {
            voters.size * 0.7
        } else {
            voters.size
        };
        commands
            .entity(id)
            .despawn_children()
            .with_children(|badges| {
                for place in &now {
                    badge(&kit, badges, Some(*place), size).insert(Chance::Vote(*place));
                }
            });
        voters.shown = now;
    }
}
