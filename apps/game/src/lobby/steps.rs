//! The steps that choose a race: a mode, then what this mode is played on.

use bevy::prelude::*;
use track::{Cup, Release};

use super::front::{Card, Goal, LEAF, Way, line};
use super::hands::Target;
use super::tiles::Leans;
use super::{Format, shown};
use crate::cardboard::{Across, Drawing, Kit, Marked};
use crate::choice::Offer;
use crate::texts::{Language, LobbyTexts};

/// Maps a cup shows at least, the empty ones included. A full cup has this many.
const MAPS: usize = 4;

struct Look {
    /// Of the name of a card.
    title: f32,
    /// Whether the name stands beside the maps, instead of above.
    beside: FlexDirection,
}

impl Look {
    fn of(cards: usize, format: Format) -> Self {
        let (title, beside) = match (format, cards) {
            (Format::Wide, ..=2) => (5.4, FlexDirection::Column),
            (Format::Wide, 3 | 4) => (3.8, FlexDirection::Row),
            (Format::Wide, _) => (3.0, FlexDirection::Column),
            (Format::Square, ..=2) => (3.6, FlexDirection::Column),
            (Format::Square, _) => (2.8, FlexDirection::Column),
            (Format::Tall, ..=3) => (3.8, FlexDirection::Column),
            (Format::Tall, _) => (2.8, FlexDirection::Column),
        };
        Self { title, beside }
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
    cards(kit, place, format, &[Card::Mode(0)], |card, _| {
        let across = match format {
            Format::Tall => Across::Height,
            Format::Square | Format::Wide => Across::Width,
        };
        let drawing = Drawing::Start(across);
        kit.hole(card, share(), drawing, (), |_| {});
        kit.sticker(card, texts.grand_prix, look.title, ());
        card.spawn(kit.text(texts.about_grand_prix, 2.8));
    });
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
    let first = leaf * LEAF;
    let seen: Vec<_> = (first..all.len().min(first + LEAF))
        .map(Card::Cup)
        .collect();
    let head = Node {
        align_items: AlignItems::Center,
        column_gap: vmin(2),
        ..default()
    };
    place.spawn(head).with_children(|head| {
        head.spawn((kit.text(texts.grand_prix, 5.4), TextLayout::no_wrap()));
        let last = (all.len() - 1) / LEAF;
        for (label, way, is_there) in [("‹", Way::Left, leaf > 0), ("›", Way::Right, leaf < last)]
        {
            if last > 0 {
                kit.button(head, label, Goal::Leaf(way), shown(is_there));
            }
        }
    });
    let look = Look::of(seen.len(), format);
    cards(kit, place, format, &seen, |card, at| {
        cup(kit, card, &look, all[at], language);
    });
}

/// Cards of the same size, in lines.
fn cards(
    kit: &Kit,
    place: &mut ChildSpawnerCommands,
    format: Format,
    seen: &[Card],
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
        for cards in seen.chunks(line) {
            rows.spawn(row.clone()).with_children(|row| {
                for card in cards {
                    let goal = Goal::Card(*card);
                    let parts = (Target(goal), Leans(vec![goal]));
                    kit.card(row, node.clone(), parts, |inner| {
                        inside(inner, card.at());
                        kit.mark(inner, &[goal], Marked::Card);
                    });
                }
                // The last line is as wide as the others.
                for _ in cards.len()..line {
                    row.spawn(share());
                }
            });
        }
    });
}

fn cup(kit: &Kit, card: &mut ChildSpawnerCommands, look: &Look, cup: &Cup, language: Language) {
    let texts = &language.texts().lobby;
    let tracks: Vec<_> = cup.tracks().collect();
    let body = Node {
        flex_direction: look.beside,
        column_gap: vmin(2),
        row_gap: vmin(1.4),
        ..share()
    };
    let words = Node {
        flex_direction: FlexDirection::Column,
        row_gap: vmin(1),
        flex_shrink: 0.0,
        width: match look.beside {
            FlexDirection::Row => percent(28),
            _ => auto(),
        },
        max_width: percent(100),
        align_items: AlignItems::FlexStart,
        ..default()
    };
    let maps = Node {
        flex_direction: FlexDirection::Column,
        row_gap: vmin(1),
        ..share()
    };
    let slots = tracks.len().max(MAPS);
    card.spawn(body).with_children(|body| {
        body.spawn(words).with_children(|words| {
            kit.sticker(words, language.of(&cup.name), look.title, ());
            let about = Node {
                column_gap: vmin(1.4),
                row_gap: vmin(0.6),
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                ..default()
            };
            words.spawn(about).with_children(|about| {
                let count = (texts.tracks)(tracks.len());
                about.spawn((kit.text(count, 2.6), TextLayout::no_wrap()));
                if cup.release == Release::Draft {
                    kit.key(about, texts.draft, 2.6);
                }
            });
        });
        body.spawn(maps).with_children(|maps| {
            for from in (0..slots).step_by(2) {
                let row = Node {
                    column_gap: vmin(1),
                    ..share()
                };
                maps.spawn(row).with_children(|row| {
                    for at in [from, from + 1] {
                        let drawing = tracks.get(at).map(|track| Drawing::Whole(&track.id));
                        kit.hole(row, share(), drawing, (), |_| {});
                    }
                });
            }
        });
    });
}

/// As much room as its neighbours, whatever is inside.
fn share() -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: vmin(0),
        min_width: vmin(0),
        min_height: vmin(0),
        ..default()
    }
}
