//! What closes the holes of the menu until their pictures are there. Each one opens in its own way.

use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

use bevy::prelude::*;

use super::{Entrance, Tile};
use crate::cardboard::whole;
use crate::paint::{INK, PAPER, Palette};
use crate::settings::{Previews, Settings};

const OPENS: Duration = Duration::from_millis(600);
/// The curtains of a theatre first part this much, then stop before they open.
const AJAR: f32 = 0.16;
const PARTS: Duration = Duration::from_millis(220);
const STOPS: Duration = Duration::from_millis(80);
const RADIUS: f32 = 0.8;
/// From a door to the next one.
const BETWEEN: Duration = Duration::from_millis(90);

pub(super) const FOLDS: [Color; 4] = [
    Color::srgb_u8(150, 28, 30),
    Color::srgb_u8(178, 38, 36),
    Color::srgb_u8(204, 54, 44),
    Color::srgb_u8(178, 38, 36),
];
pub(super) const FRINGE: Color = Color::srgb_u8(236, 184, 72);
pub(super) const SLATS: [Color; 2] = [Color::srgb_u8(134, 146, 160), Color::srgb_u8(116, 128, 143)];
pub(super) const HANDLE: Color = Color::srgb_u8(74, 84, 98);
pub(super) const TOOLBOX: Color = Color::srgb_u8(46, 128, 122);

/// What a curtain waits for.
#[derive(Clone, Copy, Component, Debug, PartialEq)]
pub(super) enum Until {
    Taken,
    /// Someone looks at it, then this long.
    Seen(Duration),
}

#[derive(Component)]
pub(super) enum Curtain {
    Closed,
    Opening { since: Duration },
}

impl Curtain {
    fn age(&self, now: Duration) -> Duration {
        match self {
            Self::Closed => Duration::ZERO,
            Self::Opening { since } => now.saturating_sub(*since),
        }
    }
}

/// From 0 to 1, slower at both ends.
pub(super) fn stroke(age: Duration, lasts: Duration) -> f32 {
    let done = age.div_duration_f32(lasts).min(1.0);
    done * done * (3.0 - 2.0 * done)
}

/// A part of a curtain, named after the side it leaves by, or the door of a box.
#[derive(Clone, Copy, Component, Debug)]
#[require(UiTransform)]
pub(super) enum Leaf {
    Left,
    Right,
    Top,
    Bottom,
    /// Turns on its left side.
    Door,
}

impl Leaf {
    /// From 0 to 1, or nothing once it is out of the hole.
    fn progress(self, age: Duration) -> Option<f32> {
        let open = match self {
            Self::Left | Self::Right => {
                let rest = stroke(age.saturating_sub(PARTS + STOPS), OPENS);
                AJAR * stroke(age, PARTS) + (1.0 - AJAR) * rest
            }
            Self::Top | Self::Bottom | Self::Door => stroke(age, OPENS),
        };
        (open < 1.0).then_some(open)
    }

    fn moved(self, open: f32) -> UiTransform {
        // The folds of a cloth gather on their way.
        let width = match self {
            Self::Left | Self::Right => 1.0 - 0.6 * open,
            Self::Top | Self::Bottom => 1.0,
            Self::Door => (open * FRAC_PI_2).cos(),
        };
        // Its inner edge goes from the middle of the hole to its side.
        let aside = 100.0 * (open - 0.5 * (1.0 - width));
        let (x, y) = match self {
            Self::Left => (-aside, 0.0),
            Self::Right => (aside, 0.0),
            Self::Top => (0.0, -100.0 * open),
            Self::Bottom => (0.0, 100.0 * open),
            Self::Door => (-50.0 * (1.0 - width), 0.0),
        };
        UiTransform {
            translation: Val2::percent(x, y),
            scale: vec2(width, 1.0),
            ..default()
        }
    }
}

/// Over the picture of a hole, below its titles.
pub(super) fn close(hole: &mut ChildSpawnerCommands, tile: Tile) {
    let place = Node {
        overflow: Overflow::clip(),
        ..whole()
    };
    hole.spawn((Curtain::Closed, Until::Taken, place, ZIndex(-1)))
        .with_children(|curtain| match tile {
            Tile::Play | Tile::Races | Tile::Tracks | Tile::Update => cloth(curtain),
            Tile::Settings => toolbox(curtain),
            Tile::Garage | Tile::Online(Entrance::Create) => shutter(curtain),
            Tile::Online(Entrance::Join) => flag(curtain),
        });
}

/// A door cut in the card, over the map of a track. They open one after the other.
pub(super) fn door(hole: &mut ChildSpawnerCommands, at: usize, palette: Palette) {
    let place = Node {
        overflow: Overflow::clip(),
        ..whole()
    };
    let door = Node {
        border: UiRect::all(vmin(0.3)),
        border_radius: BorderRadius::all(vmin(RADIUS)),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::FlexEnd,
        padding: UiRect::right(vmin(1.2)),
        ..whole()
    };
    let knob = Node {
        width: vmin(1.8),
        height: vmin(1.8),
        border_radius: BorderRadius::all(vmin(0.9)),
        ..default()
    };
    let until = Until::Seen(BETWEEN * at as u32);
    hole.spawn((Curtain::Closed, until, place))
        .with_children(|curtain| {
            curtain
                .spawn((
                    Leaf::Door,
                    door,
                    BackgroundColor(palette.card),
                    BorderColor::all(palette.cut),
                ))
                .with_child((knob, BackgroundColor(palette.cut)));
        });
}

/// Of the first or last piece of a leaf, against the sides of the hole.
fn corners(top_left: bool, top_right: bool, bottom_right: bool, bottom_left: bool) -> BorderRadius {
    let corner = |is_round| vmin(if is_round { RADIUS } else { 0.0 });
    BorderRadius::new(
        corner(top_left),
        corner(top_right),
        corner(bottom_right),
        corner(bottom_left),
    )
}

fn piece(border_radius: BorderRadius) -> Node {
    Node {
        flex_grow: 1.0,
        border_radius,
        ..default()
    }
}

fn cloth(curtain: &mut ChildSpawnerCommands) {
    const COUNT: usize = 11;
    for leaf in [Leaf::Left, Leaf::Right] {
        let is_left = matches!(leaf, Leaf::Left);
        let half = Node {
            left: if is_left { percent(0) } else { auto() },
            width: percent(50.5),
            border_radius: corners(is_left, !is_left, !is_left, is_left),
            ..whole()
        };
        // Its own colour is seen between the folds when the card leans.
        curtain
            .spawn((leaf, half, BackgroundColor(FOLDS[1])))
            .with_children(|half| {
                for at in 0..COUNT {
                    let (first, last) = (is_left && at == 0, !is_left && at == COUNT - 1);
                    let fold = piece(corners(first, last, last, first));
                    half.spawn((fold, BackgroundColor(FOLDS[at % FOLDS.len()])));
                }
                let fringe = Node {
                    top: auto(),
                    bottom: vmin(1.0),
                    height: vmin(0.8),
                    ..whole()
                };
                half.spawn((fringe, BackgroundColor(FRINGE)));
            });
    }
}

fn shutter(curtain: &mut ChildSpawnerCommands) {
    const COUNT: usize = 10;
    let column = Node {
        border_radius: BorderRadius::all(vmin(RADIUS)),
        flex_direction: FlexDirection::Column,
        ..whole()
    };
    let back = BackgroundColor(SLATS[1]);
    curtain
        .spawn((Leaf::Top, column, back))
        .with_children(|column| {
            for at in 0..COUNT {
                let (first, last) = (at == 0, at == COUNT - 1);
                let color = if last { HANDLE } else { SLATS[at % 2] };
                let slat = piece(corners(first, first, last, last));
                column.spawn((slat, BackgroundColor(color)));
            }
        });
}

/// Its lid goes up while its drawer goes down.
fn toolbox(curtain: &mut ChildSpawnerCommands) {
    for leaf in [Leaf::Top, Leaf::Bottom] {
        let is_lid = matches!(leaf, Leaf::Top);
        let half = Node {
            top: if is_lid { percent(0) } else { auto() },
            height: percent(50.5),
            border_radius: corners(is_lid, is_lid, !is_lid, !is_lid),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..whole()
        };
        let handle = Node {
            width: percent(34),
            height: vmin(1.6),
            border_radius: BorderRadius::all(vmin(0.8)),
            ..default()
        };
        let edge = Node {
            top: if is_lid { auto() } else { percent(0) },
            height: vmin(0.5),
            ..whole()
        };
        curtain
            .spawn((leaf, half, BackgroundColor(TOOLBOX)))
            .with_children(|half| {
                half.spawn((edge, BackgroundColor(HANDLE)));
                half.spawn((handle, BackgroundColor(HANDLE)));
            });
    }
}

fn flag(curtain: &mut ChildSpawnerCommands) {
    const ROWS: usize = 7;
    const COLUMNS: usize = 5;
    let column = Node {
        border_radius: BorderRadius::all(vmin(RADIUS)),
        flex_direction: FlexDirection::Column,
        ..whole()
    };
    curtain
        .spawn((Leaf::Bottom, column, BackgroundColor(PAPER)))
        .with_children(|column| {
            for y in 0..ROWS {
                column
                    .spawn(piece(BorderRadius::DEFAULT))
                    .with_children(|row| {
                        for x in 0..COLUMNS {
                            let (top, bottom) = (y == 0, y == ROWS - 1);
                            let (left, right) = (x == 0, x == COLUMNS - 1);
                            let square = piece(corners(
                                top && left,
                                top && right,
                                bottom && right,
                                bottom && left,
                            ));
                            let color = if (x + y) % 2 == 0 { INK } else { PAPER };
                            row.spawn((square, BackgroundColor(color)));
                        }
                    });
            }
        });
}

/// Opens each curtain as soon as there is something behind it.
pub(super) fn open(
    mut commands: Commands,
    (time, settings): (Res<Time<Real>>, Res<Settings>),
    stills: Res<super::preview::Stills>,
    mut curtains: Query<(
        Entity,
        &mut Curtain,
        &Until,
        &InheritedVisibility,
        &Children,
    )>,
    mut leaves: Query<(&Leaf, &mut UiTransform)>,
) {
    for (id, mut curtain, until, shown, inside) in &mut curtains {
        let (is_ready, later) = match until {
            Until::Taken => (stills.are_taken(), Duration::ZERO),
            Until::Seen(later) => (shown.get(), *later),
        };
        if matches!(*curtain, Curtain::Closed) && is_ready {
            let since = time.elapsed() + later;
            *curtain = Curtain::Opening { since };
        }
        let is_moving = settings.previews == Previews::Moving;
        let is_opening = matches!(*curtain, Curtain::Opening { .. });
        let age = curtain.age(time.elapsed());
        let mut is_open = is_opening && !is_moving;
        for leaf in inside {
            let Ok((leaf, mut place)) = leaves.get_mut(*leaf) else {
                continue;
            };
            match leaf.progress(age) {
                Some(open) => _ = place.set_if_neq(leaf.moved(open)),
                None => is_open = true,
            }
        }
        if is_open {
            commands.entity(id).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the sides of a leaf are along its way, in its own lengths from where it began.
    fn sides(leaf: Leaf, open: f32) -> [f32; 2] {
        let place = leaf.moved(open);
        let (at, scale) = match leaf {
            Leaf::Left | Leaf::Right | Leaf::Door => (place.translation.x, place.scale.x),
            Leaf::Top | Leaf::Bottom => (place.translation.y, place.scale.y),
        };
        let Val::Percent(at) = at else {
            return [f32::NAN; 2];
        };
        [-0.5, 0.5].map(|side| 0.5 + at / 100.0 + side * scale)
    }

    #[test]
    fn a_curtain_goes_from_closed_to_out_of_the_hole() {
        for leaf in [Leaf::Left, Leaf::Right, Leaf::Top, Leaf::Bottom, Leaf::Door] {
            assert_eq!(sides(leaf, 0.0), [0.0, 1.0], "{leaf:?}");
            let [first, last] = sides(leaf, 1.0);
            let is_out = match leaf {
                Leaf::Left | Leaf::Top | Leaf::Door => last < 1e-5,
                Leaf::Right | Leaf::Bottom => first > 1.0 - 1e-5,
            };
            assert!(is_out, "{leaf:?}: from {first} to {last}");
        }
        let [outer, inner] = sides(Leaf::Left, 0.5);
        assert!((inner - 0.5).abs() < 1e-5);
        assert!(inner - outer < 0.8, "its folds do not gather");
        let [hinge, edge] = sides(Leaf::Door, 0.5);
        assert!(hinge.abs() < 1e-5 && (edge - 0.5_f32.sqrt()).abs() < 1e-5);
    }

    #[test]
    fn a_curtain_waits_for_its_pictures() {
        let at = Duration::from_millis;
        assert_eq!(Curtain::Closed.age(at(9000)), Duration::ZERO);
        let opening = Curtain::Opening { since: at(1000) };
        assert_eq!(
            [900, 1000, 1300].map(|now| opening.age(at(now))),
            [0, 0, 300].map(at)
        );
    }

    #[test]
    fn a_shutter_a_flag_and_a_door_leave_in_one_smooth_stroke() {
        for leaf in [Leaf::Top, Leaf::Bottom, Leaf::Door] {
            let open = |age| leaf.progress(Duration::from_millis(age));
            assert_eq!([0, 300, 600].map(open), [Some(0.0), Some(0.5), None]);
            assert!(open(60).is_some_and(|open| open < 0.05));
        }
    }

    #[test]
    fn a_theatre_curtain_parts_then_stops_then_opens() {
        for leaf in [Leaf::Left, Leaf::Right] {
            let open = |age| leaf.progress(Duration::from_millis(age));
            let parted = [0, 110, 220, 260, 300].map(open);
            assert_eq!(parted, [0.0, 0.08, 0.16, 0.16, 0.16].map(Some));
            assert!(open(600).is_some_and(|open| (open - 0.58).abs() < 1e-5));
            assert_eq!([899, 900].map(|age| open(age).is_some()), [true, false]);
        }
    }
}
