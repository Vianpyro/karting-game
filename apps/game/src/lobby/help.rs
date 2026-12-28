//! What the keys do now, in one line at the bottom.

use bevy::prelude::*;

use super::front::{Front, Goal, Rack, Room};
use super::hands::{Hand, Hands, Target};
use super::{Entrance, Format, Place, Tile};
use crate::cardboard::{self, Workbench};
use crate::texts::{Cap, Hint};

/// What the line says now.
#[derive(Component, Default, PartialEq)]
pub(super) struct Help(Vec<(Cap, Hint)>);

pub(super) fn spawn(menu: &mut ChildSpawnerCommands) {
    let node = Node {
        left: vmin(5),
        right: vmin(5),
        top: auto(),
        bottom: vmin(5.2),
        column_gap: vmin(1.2),
        align_items: AlignItems::Center,
        ..cardboard::whole()
    };
    menu.spawn((Help::default(), node));
}

pub(super) fn tell(
    mut commands: Commands,
    front: Res<Front>,
    hands: Res<Hands>,
    place: Place,
    format: Res<Format>,
    bench: Workbench,
    line: Single<(Entity, &mut Help)>,
) {
    let (line, mut help) = line.into_inner();
    let now = hints(&front, hands.hand, &place, *format);
    if !help.set_if_neq(Help(now)) {
        return;
    }
    let kit = bench.kit();
    let texts = &bench.settings.texts().lobby;
    let size = match *format {
        Format::Tall => 2.4,
        Format::Square | Format::Wide => 3.0,
    };
    let last = help.0.len().saturating_sub(1);
    let row = Node {
        column_gap: vmin(1.2),
        align_items: AlignItems::Center,
        ..default()
    };
    commands
        .entity(line)
        .despawn_children()
        .with_children(|line| {
            for (n, &(cap, hint)) in help.0.iter().enumerate() {
                let mut node = row.clone();
                if n == last && matches!(*front, Front::Tiles(_)) {
                    node.margin.left = auto();
                } else if n > 0 {
                    node.margin.left = vmin(2.6);
                }
                let mut hint_line = line.spawn(node);
                if matches!(cap, Cap::Escape | Cap::B) {
                    hint_line.insert(Target(Goal::Back));
                }
                hint_line.with_children(|part| {
                    kit.key(part, (texts.cap)(cap), size);
                    part.spawn((kit.text((texts.hint)(hint), size), TextLayout::no_wrap()));
                });
            }
        });
}

fn hints(front: &Front, hand: Hand, place: &Place, format: Format) -> Vec<(Cap, Hint)> {
    let room = place.room();
    let on = |keyboard, gamepad| match hand {
        Hand::Gamepad(_) => gamepad,
        Hand::Keyboard | Hand::Mouse => keyboard,
    };
    let [press, back] = [on(Cap::Enter, Cap::A), on(Cap::Escape, Cap::B)];
    match front {
        Front::Tiles(tile) => {
            let does = match (tile, room) {
                (Tile::Play, Room::Stranded | Room::Home | Room::Refused) => Hint::Play,
                (Tile::Play, Room::Host) => Hint::PlayTogether,
                (Tile::Play, Room::Guest) => Hint::HostStarts,
                (Tile::Settings, _) => Hint::Settings,
                (Tile::Online(_), Room::Stranded) => Hint::NoServer,
                (Tile::Online(Entrance::Create), Room::Home) => Hint::Create,
                (Tile::Online(Entrance::Join), Room::Home) => Hint::Join,
                (Tile::Online(_), Room::Host | Room::Guest | Room::Refused) => Hint::LeaveRoom,
            };
            let change = *tile == Tile::Play && place.can_change();
            let change = change.then_some((on(Cap::Tab, Cap::X), Hint::ChangeRace));
            let mut hints = vec![(press, does), (back, Hint::Quit)];
            let karts = (on(Cap::F3, Cap::Select), Hint::Karts);
            // Elsewhere the line is full, and the button says it.
            let has_room = *tile == Tile::Play && format == Format::Wide;
            let karts = has_room.then_some(karts);
            hints.splice(1..1, change.into_iter().chain(karts));
            hints
        }
        Front::Settings(_) => vec![
            (on(Cap::Arrows, Cap::Cross), Hint::Change),
            (on(Cap::Tab, Cap::Rt), Hint::OtherPage),
            (back, Hint::Close),
        ],
        Front::Garage(rack) => vec![
            (on(Cap::Arrows, Cap::Cross), Hint::Choose),
            (
                on(Cap::Tab, Cap::Rt),
                match rack {
                    Rack::Vehicles => Hint::Drivers,
                    Rack::Drivers => Hint::Karts,
                },
            ),
            (back, Hint::Back),
        ],
        Front::Choosing { .. } => vec![(press, Hint::Choose), (back, Hint::Back)],
        Front::Code(_) => match hand {
            Hand::Gamepad(_) => vec![
                (Cap::A, Hint::Add),
                (Cap::X, Hint::Erase),
                (Cap::B, Hint::Back),
            ],
            Hand::Keyboard | Hand::Mouse => vec![(Cap::Escape, Hint::Back)],
        },
        Front::Leaving { .. } => vec![
            (press, Hint::Choose),
            (back, Hint::Stay),
            (back, Hint::HoldToLeave),
        ],
    }
}
