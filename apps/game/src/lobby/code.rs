//! The code of a room: the one being typed, and the one that friends have to type.

use bevy::prelude::*;
use protocol::invitation::RoomCode;

use super::front::{Goal, LINE};
use super::hands::Target;
use super::{Format, Front};
use crate::cardboard::{Kit, Marked};
use crate::paint::INK;
use crate::settings::Settings;
use crate::table::{Standing, Table};
use crate::texts::Texts;

/// Eight letters in a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cells {
    Room,
    Typing,
    Grid,
}

#[derive(Component)]
pub(super) struct Cell(Cells, usize);

impl Cells {
    /// Width, height and letter.
    fn size(self, format: Format) -> [f32; 3] {
        match (self, format) {
            (Self::Room, Format::Square | Format::Tall) => [2.9, 4.4, 3.2],
            (Self::Room, _) => [4.0, 5.6, 3.4],
            (_, Format::Tall) => [4.4, 6.6, 4.6],
            (_, Format::Square) => [7.6, 10.4, 6.6],
            (Self::Typing, Format::Wide) => [12.0, 15.0, 10.0],
            (Self::Grid, Format::Wide) => [8.4, 10.4, 7.0],
        }
    }
}

pub(super) fn cells(kit: &Kit, parent: &mut ChildSpawnerCommands, cells: Cells, format: Format) {
    let [width, height, size] = cells.size(format);
    let gap = if cells == Cells::Room { 0.4 } else { 1.0 };
    let row = Node {
        max_width: percent(100),
        column_gap: vmin(gap),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    };
    let cell = Node {
        width: vmin(width),
        // Cells stay of one size when they shrink, whatever their letters.
        min_width: vmin(0),
        height: vmin(height),
        border: UiRect::all(vmin(0.4)),
        border_radius: BorderRadius::all(vmin(0.8)),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    };
    let dash = Node {
        width: vmin(width * 0.26),
        height: vmin(height * 0.09),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    parent.spawn(row).with_children(|row| {
        for n in 0..RoomCode::LENGTH {
            if n == RoomCode::LENGTH / 2 {
                row.spawn((dash.clone(), BackgroundColor(kit.palette().text)));
            }
            row.spawn((
                Cell(cells, n),
                cell.clone(),
                BackgroundColor(Color::NONE),
                BorderColor::all(Color::NONE),
            ))
            .with_child(kit.ink("", size, INK));
        }
    });
}

/// The card that both ways to type a code share, under its title.
fn card(kit: &Kit, place: &mut ChildSpawnerCommands, texts: &Texts) -> Node {
    place.spawn(kit.text(texts.lobby.code, 5.4));
    Node {
        flex_direction: FlexDirection::Column,
        flex_grow: 1.0,
        flex_basis: vmin(0),
        row_gap: vmin(3),
        padding: UiRect::all(vmin(4)),
        ..default()
    }
}

pub(super) fn typing(kit: &Kit, place: &mut ChildSpawnerCommands, format: Format, texts: &Texts) {
    let centred = Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..card(kit, place, texts)
    };
    kit.card(place, centred, (), |card| {
        cells(kit, card, Cells::Typing, format);
        let words = kit.text(texts.lobby.type_code, 3.4);
        card.spawn((words, TextLayout::justify(Justify::Center)));
    });
}

pub(super) fn grid(kit: &Kit, place: &mut ChildSpawnerCommands, format: Format, texts: &Texts) {
    let node = card(kit, place, texts);
    kit.card(place, node, (), |card| {
        cells(kit, card, Cells::Grid, format);
        letters(kit, card);
    });
}

fn letters(kit: &Kit, card: &mut ChildSpawnerCommands) {
    let lines = RoomCode::DIGITS.len() / LINE;
    let grid = Node {
        display: Display::Grid,
        flex_grow: 1.0,
        flex_basis: vmin(0),
        grid_template_columns: RepeatedGridTrack::flex(LINE as u16, 1.0),
        grid_template_rows: RepeatedGridTrack::flex(lines as u16, 1.0),
        column_gap: vmin(1.4),
        row_gap: vmin(1.4),
        ..default()
    };
    let key = Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        border_radius: BorderRadius::all(vmin(0.8)),
        ..default()
    };
    card.spawn(grid).with_children(|grid| {
        for (at, letter) in RoomCode::DIGITS.iter().enumerate() {
            let goal = Goal::Letter(at);
            let paper = BackgroundColor(kit.palette().paper);
            grid.spawn((key.clone(), paper, Target(goal)))
                .with_children(|key| {
                    key.spawn(kit.ink(char::from(*letter), 4.0, INK));
                    kit.mark(key, &[goal], Marked::Hole);
                });
        }
    });
}

pub(super) fn tell(
    front: Res<Front>,
    table: Res<Table>,
    settings: Res<Settings>,
    mut cells: Query<(&Cell, &Children, &mut BackgroundColor, &mut BorderColor)>,
    mut texts: Query<&mut Text>,
) {
    let palette = settings.theme().palette();
    let typed = match &*front {
        Front::Code(draft) => draft.letters().to_owned(),
        _ => String::new(),
    };
    let room = match table.standing() {
        Standing::In(code) => code.to_string().replace('-', ""),
        _ => String::new(),
    };
    for (Cell(cells, n), children, mut ground, mut border) in &mut cells {
        let letters = match cells {
            Cells::Room => &room,
            Cells::Typing | Cells::Grid => &typed,
        };
        let letter = letters.chars().nth(*n);
        let (paper, edge) = match letter {
            Some(_) => (palette.paper, palette.paper),
            None if *n == letters.len() => (Color::NONE, palette.mark),
            None => (Color::NONE, palette.cut),
        };
        ground.set_if_neq(BackgroundColor(paper));
        border.set_if_neq(BorderColor::all(edge));
        for child in children {
            if let Ok(mut text) = texts.get_mut(*child) {
                text.set_if_neq(Text(letter.map(String::from).unwrap_or_default()));
            }
        }
    }
}
