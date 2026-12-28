use bevy::prelude::*;
use sim::{LAPS, Race};

use crate::Screen;
use crate::paint::{GameFont, INK, PLAYERS};
use crate::race::{Driving, Show, lap_of};
use crate::settings::Settings;
use crate::views::{self, View};

/// "GO" stays this long after the start.
const GO: f32 = 1.0;

pub fn plugin(app: &mut App) {
    app.init_resource::<GameFont>()
        .init_resource::<Settings>()
        .add_systems(
            OnEnter(Screen::Race),
            spawn.in_set(Show).after(views::spawn),
        )
        .add_systems(Update, write.run_if(resource_exists::<Driving>));
}

#[derive(Clone, Copy, Component)]
enum Label {
    Rank,
    Lap,
    Speed,
    Centre,
}

/// The view a label belongs to.
#[derive(Component)]
struct On(Entity);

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
                            Node {
                                padding: UiRect::axes(px(14), px(2)),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(PLAYERS[view.kart.index()]),
                            children![(
                                Text::new((view.kart.index() + 1).to_string()),
                                font.sized(FontSize::Vh(4.0)),
                                TextColor(INK),
                            )],
                        ),
                        text(Label::Rank, 5.0),
                    ],
                ),
                (corner(Val::Auto, px(20)), children![text(Label::Lap, 3.6)]),
                (
                    Node {
                        position_type: PositionType::Absolute,
                        bottom: px(16),
                        left: px(20),
                        ..default()
                    },
                    children![text(Label::Speed, 4.4)],
                ),
                text(Label::Centre, 12.0),
            ],
        ));
    }
}

fn write(
    driving: Res<Driving>,
    settings: Res<Settings>,
    views: Query<&View>,
    mut labels: Query<(&Label, &On, &mut Text)>,
) {
    let texts = settings.texts();
    let race = driving.race();
    let ranking = race.ranking();
    for (label, on, mut text) in &mut labels {
        let Ok(view) = views.get(on.0) else { continue };
        let Some((_, kart)) = race.karts().find(|(id, _)| *id == view.kart) else {
            continue;
        };
        let rank = ranking.iter().take_while(|id| **id != view.kart).count() + 1;
        let time = race.time_of(kart);
        let line = match label {
            Label::Rank => (texts.ordinal)(rank),
            Label::Lap => {
                let lap = lap_of(kart);
                let clock = time.unwrap_or(race.clock()).max(0.0);
                (texts.lap)(lap, LAPS, &minutes(clock, 1))
            }
            Label::Speed => kilometres_per_hour(kart.body().speed()),
            Label::Centre => match time {
                Some(time) => format!("{}\n{}", (texts.ordinal)(rank), minutes(time, 2)),
                None if driving.is_waiting() => texts.lost.into(),
                None => countdown(race, texts.go),
            },
        };
        if text.0 != line {
            text.0 = line;
        }
    }
}

fn kilometres_per_hour(speed: f32) -> String {
    format!("{:.0} km/h", speed.abs() * 3.6)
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
    fn a_kart_that_goes_backwards_has_a_speed_too() {
        assert_eq!(kilometres_per_hour(25.0), "90 km/h");
        assert_eq!(kilometres_per_hour(-2.5), "9 km/h");
        assert_eq!(kilometres_per_hour(-0.01), "0 km/h");
    }

    #[test]
    fn times_have_two_digits_of_seconds() {
        assert_eq!(minutes(5.27, 1), "0:05.2");
        assert_eq!(minutes(83.456, 2), "1:23.45");
        assert_eq!(minutes(600.0, 1), "10:00.0");
    }
}
