//! What the keys do now, in one line at the bottom.

use bevy::prelude::*;

use super::front::{Front, Goal, Rack, Room};
use super::hands::{Hand, Hands, Target};
use super::mine::{Deed, Mine};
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
    let now = hints(&front, hands.hand, &place);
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
                if matches!(cap, Cap::Escape | Cap::B | Cap::Close) {
                    hint_line.insert(Target(Goal::Back));
                }
                hint_line.with_children(|part| {
                    kit.key(part, (texts.cap)(cap), size);
                    part.spawn((kit.text((texts.hint)(hint), size), TextLayout::no_wrap()));
                });
            }
        });
}

fn hints(front: &Front, hand: Hand, place: &Place) -> Vec<(Cap, Hint)> {
    let room = place.room();
    let [arrows, press, back, page, other] = match hand {
        Hand::Gamepad(_) => [Cap::Cross, Cap::A, Cap::B, Cap::Rt, Cap::X],
        Hand::Phone(_) => [Cap::Arrows, Cap::Ok, Cap::Close, Cap::More, Cap::More],
        Hand::Keyboard | Hand::Mouse => [Cap::Arrows, Cap::Enter, Cap::Escape, Cap::Tab, Cap::Tab],
    };
    match front {
        Front::Tiles(tile) => {
            let does = match (tile, room) {
                (Tile::Play, Room::Guest) => Hint::Ready,
                (Tile::Play, _) if place.votes() => Hint::Vote,
                (Tile::Play, Room::Stranded | Room::Home | Room::Refused) => Hint::Play,
                (Tile::Play, Room::Member) => Hint::PlayTogether,
                (Tile::Races, _) => Hint::Races,
                (Tile::Tracks, _) => Hint::Tracks,
                (Tile::Garage, _) => Hint::Garage,
                (Tile::Update, _) => Hint::Download,
                (Tile::Settings, _) => Hint::Settings,
                (Tile::Online(_), Room::Stranded) => Hint::NoServer,
                (Tile::Online(Entrance::Create), Room::Home) => Hint::Create,
                (Tile::Online(Entrance::Join), Room::Home) => Hint::Join,
                (Tile::Online(_), Room::Member | Room::Guest | Room::Refused) => Hint::LeaveRoom,
            };
            let change =
                matches!(tile, Tile::Play | Tile::Races | Tile::Tracks) && place.can_change();
            let change = change.then_some((other, Hint::ChangeRace));
            let mut hints = vec![(press, does)];
            hints.extend(change);
            let has_code = matches!((tile, room), (Tile::Online(_), Room::Member | Room::Guest));
            if has_code && hand == Hand::Mouse {
                hints.push((Cap::Click, Hint::CopyCode));
            }
            hints.push((back, Hint::Quit));
            hints
        }
        Front::Settings(_) => vec![
            (arrows, Hint::Change),
            (page, Hint::OtherPage),
            (back, Hint::Close),
        ],
        Front::Garage(rack) => vec![
            (arrows, Hint::Choose),
            (
                page,
                match rack {
                    Rack::Vehicles => Hint::Drivers,
                    Rack::Drivers => Hint::Karts,
                },
            ),
            (back, Hint::Back),
        ],
        Front::Choosing { .. } => vec![(press, Hint::Choose), (back, Hint::Back)],
        Front::Races(_) if place.album.0.is_empty() => vec![(back, Hint::Back)],
        Front::Races(_) => vec![
            (press, Hint::Watch),
            (other, Hint::KeepRace),
            (back, Hint::Back),
        ],
        Front::Mine(Mine::Naming { .. }) => vec![(press, Hint::Choose), (back, Hint::Back)],
        Front::Mine(Mine::One { deed, .. })
            if *deed == Deed::Race && matches!(room, Room::Member | Room::Guest) =>
        {
            vec![(press, Hint::OnlyHere), (back, Hint::Back)]
        }
        Front::Mine(_) => vec![(press, Hint::Choose), (back, Hint::Back)],
        Front::Code(_) => match hand {
            Hand::Gamepad(_) | Hand::Phone(_) => {
                vec![(press, Hint::Add), (other, Hint::Erase), (back, Hint::Back)]
            }
            Hand::Keyboard | Hand::Mouse => {
                vec![(Cap::Paste, Hint::PasteCode), (back, Hint::Back)]
            }
        },
        Front::Leaving { .. } => {
            let mut hints = vec![(press, Hint::Choose), (back, Hint::Stay)];
            if !matches!(hand, Hand::Phone(_)) {
                hints.push((back, Hint::HoldToLeave));
            }
            hints
        }
    }
}
