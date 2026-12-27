//! The question before the game closes.

use bevy::prelude::*;

use super::front::Goal;
use super::hands::Target;
use super::tiles::Leans;
use super::{Format, Front};
use crate::cardboard::{self, Kit, Marked};
use crate::texts::Texts;

/// How much of the hold is done.
#[derive(Component)]
pub(super) struct Held;

pub(super) fn spawn(kit: &Kit, place: &mut ChildSpawnerCommands, format: Format, texts: &Texts) {
    let texts = &texts.lobby;
    let size = match format {
        Format::Tall => 4.6,
        Format::Square => 5.4,
        Format::Wide => 7.6,
    };
    let row = Node {
        height: vmin(26),
        column_gap: vmin(3.4),
        ..default()
    };
    let card = Node {
        flex_grow: 1.0,
        flex_basis: vmin(0),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    };
    let bar = Node {
        left: vmin(3),
        right: vmin(3),
        top: auto(),
        bottom: vmin(2.4),
        height: vmin(2.6),
        border_radius: BorderRadius::MAX,
        ..cardboard::whole()
    };
    let fill = Node {
        width: percent(0),
        height: percent(100),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    place.spawn(kit.text(texts.leave_game, 5.4));
    place.spawn(row).with_children(|row| {
        let parts = (Target(Goal::Stay), Leans(vec![Goal::Stay]));
        kit.card(row, card.clone(), parts, |card| {
            kit.sticker(card, texts.stay, size, ());
            kit.mark(card, &[Goal::Stay], Marked::Card);
        });
        let parts = (Target(Goal::Leave), Leans(vec![Goal::Leave]));
        kit.card(row, card, parts, |card| {
            kit.sticker(card, texts.leave, size, ());
            let empty = BackgroundColor(Color::srgba_u8(20, 10, 0, 89));
            let full = BackgroundColor(kit.palette().mark);
            card.spawn((bar, empty)).with_child((Held, fill, full));
            kit.mark(card, &[Goal::Leave], Marked::Card);
        });
    });
}

pub(super) fn tell(
    front: Res<Front>,
    time: Res<Time<Real>>,
    mut bars: Query<&mut Node, With<Held>>,
) {
    let width = percent(100.0 * front.held(time.elapsed()).unwrap_or(0.0));
    for mut bar in &mut bars {
        if bar.width != width {
            bar.width = width;
        }
    }
}
