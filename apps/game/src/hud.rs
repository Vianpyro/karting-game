use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sim::{Item, Kart, LAPS, Race, Readiness, Slot};

use crate::Screen;
use crate::cardboard;
use crate::paint::{GameFont, INK, PAPER, PLAYERS};
use crate::pictures::Pictures;
use crate::players::{Control, LocalPlayers};
use crate::race::{Driving, Show, lap_of};
use crate::screening::Reel;
use crate::settings::Settings;
use crate::spectate::Picture;
use crate::table::Table;
use crate::texts::Texts;
use crate::views::{self, Sight, View};

/// "GO" stays this long after the start.
const GO: f32 = 1.0;
/// How many items a second pass while one is drawn.
const PASSING: f32 = 11.0;

pub fn plugin(app: &mut App) {
    app.init_resource::<GameFont>()
        .init_resource::<Settings>()
        .init_resource::<Pictures>()
        .add_systems(
            OnEnter(Screen::Race),
            spawn.in_set(Show).after(views::spawn),
        )
        .add_systems(
            Update,
            (write, tell_items).run_if(resource_exists::<Driving>),
        );
}

#[derive(Clone, Copy, Component)]
enum Label {
    /// Of the kart in the picture.
    Number,
    Rank,
    Lap,
    Centre,
    /// The key that uses what the player found.
    Item,
    /// What comes after the race, for whoever has finished it.
    Next,
}

/// The view a label belongs to.
#[derive(Component)]
struct On(Entity);

/// In the colour of the kart in the picture.
#[derive(Component)]
struct Chip;

/// Shown in the middle while the server is silent.
#[derive(Component)]
struct Unlinked;

/// What the kart in the picture found in a box.
#[derive(Component)]
struct Found;

fn spawn(mut commands: Commands, font: Res<GameFont>, views: Query<(Entity, &View), Added<View>>) {
    for (camera, view) in &views {
        let text = |label, size| {
            (
                label,
                On(camera),
                Text::default(),
                font.sized(FontSize::Vh(size)),
                TextColor(Color::WHITE),
                TextShadow {
                    offset: Vec2::splat(2.0),
                    color: INK,
                },
                TextLayout::justify(Justify::Center),
            )
        };
        let corner = |left: Val, right: Val| Node {
            position_type: PositionType::Absolute,
            top: px(16),
            left,
            right,
            column_gap: px(12),
            align_items: AlignItems::Center,
            ..default()
        };
        commands
            .spawn((
                DespawnOnExit(Screen::Race),
                UiTargetCamera(camera),
                On(camera),
                Unlinked,
                Visibility::Hidden,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::top(percent(18)),
                    ..default()
                },
            ))
            .with_children(|icon| cardboard::unlinked(icon, 12.0));
        commands.spawn((
            DespawnOnExit(Screen::Race),
            UiTargetCamera(camera),
            Node {
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                padding: UiRect::top(percent(18)),
                ..default()
            },
            children![
                (
                    corner(px(20), Val::Auto),
                    children![
                        (
                            Chip,
                            On(camera),
                            Node {
                                padding: UiRect::axes(px(14), px(2)),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(PLAYERS[view.kart.index()]),
                            children![(
                                Label::Number,
                                On(camera),
                                Text::default(),
                                font.sized(FontSize::Vh(4.0)),
                                TextColor(INK),
                            )],
                        ),
                        text(Label::Rank, 5.0),
                    ],
                ),
                (
                    Found,
                    On(camera),
                    Node {
                        position_type: PositionType::Absolute,
                        top: vh(10),
                        left: px(20),
                        width: vh(12),
                        height: vh(12),
                        padding: UiRect::all(vh(1)),
                        border: UiRect::all(vh(0.5)),
                        border_radius: BorderRadius::all(vh(2)),
                        ..default()
                    },
                    BackgroundColor(PAPER),
                    BorderColor::all(INK),
                    Visibility::Hidden,
                    children![(
                        ImageNode::default(),
                        Node {
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                    )],
                ),
                (
                    Node {
                        position_type: PositionType::Absolute,
                        top: vh(22.5),
                        left: px(20),
                        width: vh(12),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    children![text(Label::Item, 2.4)],
                ),
                (corner(Val::Auto, px(20)), children![text(Label::Lap, 3.6)]),
                text(Label::Centre, 12.0),
                (
                    Node {
                        position_type: PositionType::Absolute,
                        bottom: percent(12),
                        ..default()
                    },
                    children![text(Label::Next, 3.0)],
                ),
            ],
        ));
    }
}

/// Who is ready for the next race.
#[derive(SystemParam)]
struct Next<'w> {
    table: Option<Res<'w, Table>>,
    players: Option<Res<'w, LocalPlayers>>,
    picture: Option<Res<'w, Picture>>,
    reel: Option<Res<'w, Reel>>,
}

impl Next<'_> {
    /// For the player of this view, or for all of them in front of a single picture.
    fn line(&self, rank: usize, texts: &Texts) -> String {
        if let Some(reel) = &self.reel {
            return reel.help(texts).into();
        }
        let (Some(table), Some(players)) = (&self.table, &self.players) else {
            return String::new();
        };
        let Some(room) = table.view() else {
            return String::new();
        };
        if let Some(seconds) = room.wait.seconds() {
            return (texts.lobby.countdown)(seconds);
        }
        let everyone: Vec<_> = room
            .present()
            .flat_map(|station| &station.players)
            .collect();
        let count = everyone
            .iter()
            .filter(|one| one.stance.readiness() == Readiness::Ready)
            .count();
        let is_whole = self.picture.as_deref() == Some(&Picture::Whole);
        let mut here = players.iter().enumerate();
        let waits = here.any(|(player, one)| {
            (is_whole || player == rank) && one.stance.readiness() == Readiness::Preparing
        });
        let own = if waits {
            Readiness::Preparing
        } else {
            Readiness::Ready
        };
        (texts.next)(own, count, everyone.len())
    }
}

fn write(
    driving: Res<Driving>,
    settings: Res<Settings>,
    next: Next,
    views: Query<&View>,
    mut labels: Query<(&Label, &On, &mut Text)>,
    mut chips: Query<(&On, &mut BackgroundColor), With<Chip>>,
    mut links: Query<(&On, &mut Visibility), With<Unlinked>>,
) {
    let texts = settings.texts();
    let race = driving.race();
    let key = |view: &View, kart: &Kart| {
        let is_theirs = view.sight == Sight::Own && matches!(kart.bag.slot, Slot::Holding(_));
        let player = next.players.as_ref()?.iter().nth(view.rank)?;
        match player.control {
            Control::Holding { device, .. } if is_theirs => Some((texts.lobby.cap)(device.item())),
            Control::Holding { .. } | Control::Phone(_) => None,
        }
    };
    let ranking = race.ranking();
    for (on, mut visibility) in &mut links {
        let Ok(view) = views.get(on.0) else { continue };
        let shown = view.shown();
        let timed = race
            .kart(shown)
            .is_some_and(|kart| race.time_of(kart).is_some());
        let lost = view.sight == Sight::Own && !timed && driving.is_waiting();
        visibility.set_if_neq(if lost {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
    for (on, mut color) in &mut chips {
        if let Ok(view) = views.get(on.0) {
            color.set_if_neq(PLAYERS[view.shown().index()].into());
        }
    }
    for (label, on, mut text) in &mut labels {
        let Ok(view) = views.get(on.0) else { continue };
        let shown = view.shown();
        let Some(kart) = race.kart(shown) else {
            continue;
        };
        let rank = ranking.iter().take_while(|id| **id != shown).count() + 1;
        let time = race.time_of(kart);
        let line = match label {
            Label::Number => (shown.index() + 1).to_string(),
            Label::Rank => (texts.ordinal)(rank),
            Label::Lap => {
                let lap = lap_of(kart);
                let clock = time.unwrap_or(race.clock()).max(0.0);
                (texts.lap)(lap, LAPS, &minutes(clock, 1))
            }
            Label::Item => key(view, kart).unwrap_or_default().into(),
            Label::Next if view.sight == Sight::Own && next.reel.is_none() => String::new(),
            Label::Next => next.line(view.rank, texts),
            Label::Centre => match time {
                _ if view.sight != Sight::Own => String::new(),
                Some(time) => format!("{}\n{}", (texts.ordinal)(rank), minutes(time, 2)),
                None if driving.is_waiting() => String::new(),
                None => countdown(race, texts.go),
            },
        };
        if text.0 != line {
            text.0 = line;
        }
    }
}

fn tell_items(
    driving: Res<Driving>,
    pictures: Res<Pictures>,
    views: Query<&View>,
    mut found: Query<(&On, &Children, &mut Visibility), With<Found>>,
    mut images: Query<&mut ImageNode>,
) {
    let race = driving.race();
    for (on, children, mut shown) in &mut found {
        let kart = views
            .get(on.0)
            .ok()
            .and_then(|view| race.kart(view.shown()));
        let item = kart.and_then(|kart| found_by(kart, race.clock()));
        shown.set_if_neq(match item {
            Some(_) => Visibility::Inherited,
            None => Visibility::Hidden,
        });
        let Some(item) = item else { continue };
        for child in children {
            if let Ok(mut image) = images.get_mut(*child)
                && image.image != *pictures.of(item)
            {
                image.image = pictures.of(item).clone();
            }
        }
    }
}

/// They all pass while one is drawn.
fn found_by(kart: &Kart, clock: f32) -> Option<Item> {
    match kart.bag.slot {
        Slot::Empty => None,
        Slot::Drawing { .. } => {
            let passed = (clock * PASSING) as usize;
            Some(Item::ALL[passed % Item::ALL.len()])
        }
        Slot::Holding(item) => Some(item),
    }
}

fn countdown(race: &Race, go: &str) -> String {
    match race.clock() {
        before if before < 0.0 => format!("{}", (-before).ceil()),
        after if after < GO => go.into(),
        _ => String::new(),
    }
}

pub(crate) fn minutes(seconds: f32, decimals: usize) -> String {
    let unit = 10_u32.pow(decimals as u32);
    let whole = (seconds * unit as f32) as u32;
    let (minutes, rest) = (whole / (60 * unit), whole % (60 * unit));
    format!("{minutes}:{:02}.{:0decimals$}", rest / unit, rest % unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_have_two_digits_of_seconds() {
        assert_eq!(minutes(5.27, 1), "0:05.2");
        assert_eq!(minutes(83.456, 2), "1:23.45");
        assert_eq!(minutes(600.0, 1), "10:00.0");
    }
}
