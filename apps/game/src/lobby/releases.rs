//! The versions, above the tiles. A newer release takes their place.

use bevy::prelude::*;

use super::front::Goal;
use super::{Format, Tile};
use crate::VERSION;
use crate::cardboard::{Marked, Workbench};
use crate::versions::Versions;

const UPDATE: Goal = Goal::Tile(Tile::Update);

/// What is written now.
#[derive(Component, Default, PartialEq)]
pub(super) struct Label(Option<Says>);

#[derive(PartialEq)]
enum Says {
    Update(String),
    /// Of the game, then of the server once it is known.
    Versions(Vec<String>),
}

pub(super) fn spawn(menu: &mut ChildSpawnerCommands) {
    let node = Node {
        position_type: PositionType::Absolute,
        // As the tiles below.
        right: vmin(43),
        height: vmin(14.6),
        align_items: AlignItems::End,
        ..default()
    };
    menu.spawn((Label::default(), node));
}

pub(super) fn tell(
    mut commands: Commands,
    versions: Res<Versions>,
    format: Res<Format>,
    bench: Workbench,
    label: Single<(Entity, &mut Label)>,
) {
    let (entity, mut label) = label.into_inner();
    let texts = &bench.settings.texts().lobby;
    let says = match versions.update() {
        Some(update) => Says::Update((texts.update)(&update)),
        None => {
            let game = (texts.game_version)(VERSION);
            let server = versions
                .server()
                .map(|server| (texts.server_version)(&server));
            Says::Versions([game].into_iter().chain(server).collect())
        }
    };
    if !label.set_if_neq(Label(Some(says))) {
        return;
    }
    let kit = bench.kit();
    let direction = match *format {
        Format::Tall => FlexDirection::Row,
        Format::Square | Format::Wide => FlexDirection::Column,
    };
    commands
        .entity(entity)
        .despawn_children()
        .with_children(|place| match &label.0 {
            Some(Says::Update(words)) => {
                place.spawn(Node::default()).with_children(|place| {
                    kit.button(place, words, UPDATE, ());
                    kit.mark(place, &[UPDATE], Marked::Hole);
                });
            }
            Some(Says::Versions(lines)) => {
                // Clear of the line around a chosen tile.
                let last = Node {
                    margin: UiRect::bottom(vmin(1.2)),
                    flex_direction: direction,
                    align_items: AlignItems::End,
                    column_gap: vmin(1.6),
                    ..default()
                };
                place.spawn(last).with_children(|place| {
                    for line in lines {
                        place.spawn((kit.text(line, 2.0), TextLayout::no_wrap()));
                    }
                });
            }
            None => {}
        });
}
