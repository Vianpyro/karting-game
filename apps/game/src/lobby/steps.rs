//! The steps that choose a race: a mode, then what this mode is played on.

use bevy::prelude::*;
use track::{Cup, Release};

use super::curtain;
use super::front::{Card, Goal, Way, line, opened};
use super::hands::Target;
use super::preview::{Pane, Shows};
use super::tiles::Leans;
use super::{Format, shown};
use crate::cardboard::{Across, Drawing, Kit, Marked};
use crate::choice::Offer;
use crate::texts::{Language, LobbyTexts};

pub(super) struct Look {
    /// Of the name of a card.
    pub(super) title: f32,
    /// Those of a longer name are on two lines.
    letters: usize,
    /// Maps side by side.
    across: usize,
}

impl Look {
    pub(super) fn of(cards: usize, format: Format) -> Self {
        let (title, letters, across) = match (format, cards) {
            (Format::Wide, ..=2) => (4.3, 24, 2),
            (Format::Wide, 3 | 4) => (3.8, 24, 4),
            (Format::Wide, _) => (3.0, 13, 4),
            (Format::Square, ..=2) => (2.9, 24, 2),
            (Format::Square, _) => (2.8, 13, 2),
            (Format::Tall, ..=3) => (3.8, 24, 2),
            (Format::Tall, _) => (2.8, 13, 2),
        };
        Self {
            title,
            letters,
            across,
        }
    }

    /// In two lines at most, whatever a player wrote.
    pub(super) fn fitted(&self, name: &str) -> String {
        let lines = self.lines(name);
        let room = self.letters * LETTER;
        let short = |line: &str| {
            if line.chars().map(width).sum::<usize>() <= room {
                return line.to_owned();
            }
            let ends = line.char_indices().scan(LETTER, |wide, (at, letter)| {
                *wide += width(letter);
                (*wide <= room).then_some(at + letter.len_utf8())
            });
            format!("{}…", &line[..ends.last().unwrap_or(0)])
        };
        lines.split('\n').map(short).collect::<Vec<_>>().join("\n")
    }

    pub(super) fn lines(&self, name: &str) -> String {
        let middle = name.len() / 2;
        let spaces = name.match_indices(' ').map(|(at, _)| at);
        match spaces.min_by_key(|at| at.abs_diff(middle)) {
            Some(at) if name.chars().count() > self.letters => {
                format!("{}\n{}", &name[..at], &name[at + 1..])
            }
            _ => name.to_owned(),
        }
    }
}

/// The width of most letters, in the unit of `width`.
const LETTER: usize = 2;

/// About how wide a letter is in the font of the menus.
fn width(letter: char) -> usize {
    match letter {
        'W' | 'w' | 'M' | '@' | '%' | '…' => 4,
        'm' => 3,
        _ if letter.is_uppercase() => 3,
        _ => LETTER,
    }
}

pub(super) fn modes(
    kit: &Kit,
    place: &mut ChildSpawnerCommands,
    format: Format,
    texts: &LobbyTexts,
) {
    place.spawn(kit.text(texts.mode, 5.4));
    let look = Look::of(1, format);
    cards(
        kit,
        place,
        format,
        &[Goal::Card(Card::Mode(0))],
        |card, _| {
            let across = match format {
                Format::Tall => Across::Height,
                Format::Square | Format::Wide => Across::Width,
            };
            let drawing = Drawing::Start(across);
            kit.hole(card, share(), drawing, (), |_| {});
            kit.sticker(card, texts.grand_prix, look.title, ());
            card.spawn(kit.text(texts.about_grand_prix, 2.8));
        },
    );
}

/// Some of the cups, from the first one of this leaf.
pub(super) fn cups(
    kit: &Kit,
    place: &mut ChildSpawnerCommands,
    format: Format,
    offer: &Offer,
    leaf: usize,
    language: Language,
) {
    let texts = &language.texts().lobby;
    let all: Vec<_> = offer.cups().collect();
    let (seen, sides) = opened(leaf, all.len());
    let all = &all[seen.clone()];
    let seen: Vec<_> = seen.map(|cup| Goal::Card(Card::Cup(cup))).collect();
    let head = Node {
        align_items: AlignItems::Center,
        column_gap: vmin(2),
        ..default()
    };
    place.spawn(head).with_children(|head| {
        head.spawn((kit.text(texts.grand_prix, 5.4), TextLayout::no_wrap()));
        if let Some([left, right]) = sides {
            kit.button(head, "‹", Goal::Leaf(Way::Left), shown(left));
            kit.button(head, "›", Goal::Leaf(Way::Right), shown(right));
        }
    });
    let look = Look::of(seen.len(), format);
    cards(kit, place, format, &seen, |card, at| {
        let Goal::Card(Card::Cup(number)) = seen[at] else {
            return;
        };
        cup(kit, card, &look, (number, all[at]), language);
    });
}

/// Cards of the same size, in lines.
pub(super) fn cards(
    kit: &Kit,
    place: &mut ChildSpawnerCommands,
    format: Format,
    seen: &[Goal],
    inside: impl Fn(&mut ChildSpawnerCommands, usize),
) {
    let line = line(seen.len(), format.columns());
    let gap = vmin(3.4);
    let row = Node {
        column_gap: gap,
        justify_content: JustifyContent::Center,
        ..share()
    };
    let rows = Node {
        flex_direction: FlexDirection::Column,
        row_gap: gap,
        ..share()
    };
    let node = Node {
        flex_direction: FlexDirection::Column,
        row_gap: vmin(1.4),
        padding: UiRect::all(vmin(2.4)),
        max_width: match (seen.len(), format) {
            (1, Format::Square | Format::Wide) => percent(60),
            _ => auto(),
        },
        ..share()
    };
    place.spawn(rows).with_children(|rows| {
        for (above, cards) in seen.chunks(line).enumerate() {
            rows.spawn(row.clone()).with_children(|row| {
                for (at, goal) in cards.iter().enumerate() {
                    let goal = *goal;
                    let parts = (Target(goal), Leans(vec![goal]));
                    kit.card(row, node.clone(), parts, |inner| {
                        inside(inner, above * line + at);
                        kit.mark(inner, &[goal], Marked::Card);
                    });
                }
                // The last line is as wide as the others.
                for _ in cards.len()..line {
                    row.spawn(node.clone());
                }
            });
        }
    });
}

fn cup(
    kit: &Kit,
    card: &mut ChildSpawnerCommands,
    look: &Look,
    (number, cup): (usize, &Cup),
    language: Language,
) {
    let texts = &language.texts().lobby;
    let tracks: Vec<_> = cup.tracks().collect();
    let body = Node {
        flex_direction: FlexDirection::Column,
        row_gap: vmin(1.4),
        ..share()
    };
    let words = Node {
        align_items: AlignItems::Center,
        flex_wrap: FlexWrap::Wrap,
        column_gap: vmin(2),
        row_gap: vmin(0.6),
        ..default()
    };
    let maps = Node {
        flex_direction: FlexDirection::Column,
        row_gap: vmin(1),
        ..share()
    };
    card.spawn(body).with_children(|body| {
        body.spawn(words).with_children(|words| {
            let name = look.lines(language.of(&cup.name));
            kit.sticker(words, &name, look.title, ());
            let count = (texts.tracks)(tracks.len());
            words.spawn((kit.text(count, 2.6), TextLayout::no_wrap()));
            if cup.release == Release::Draft {
                kit.key(words, texts.draft, 2.6);
            }
        });
        body.spawn(maps).with_children(|maps| {
            let across = look.across.min(tracks.len()).max(1);
            for (line, held) in tracks.chunks(across).enumerate() {
                let row = Node {
                    column_gap: vmin(1),
                    ..share()
                };
                maps.spawn(row).with_children(|row| {
                    for (at, track) in held.iter().enumerate() {
                        let at = line * across + at;
                        let map = Drawing::Whole(&track.id);
                        let shows = Shows(Pane::Track { cup: number, at });
                        kit.hole(row, share(), map, shows, |hole| {
                            curtain::door(hole, at, kit.palette());
                        });
                    }
                    // The last map is as wide as the others.
                    for _ in held.len()..across {
                        row.spawn(share());
                    }
                });
            }
        });
    });
}

/// As much room as its neighbours, whatever is inside.
pub(super) fn share() -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: vmin(0),
        ..default()
    }
}
