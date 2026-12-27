//! The pinned values, in a corner of the screen even while the debug mode is closed.

use bevy::prelude::*;

use super::metrics::Cost;
use super::preferences::Preferences;
use super::readings::Readings;
use crate::paint::{GameFont, PAPER};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<GameFont>()
        .add_systems(Update, (keep, write).chain().after(super::readings::Read));
}

#[derive(Component)]
struct Pinned;

#[derive(Clone, Copy, Component)]
enum Column {
    Names,
    Values,
}

const BACK: Color = Color::srgba(0.05, 0.05, 0.1, 0.8);

fn keep(
    mut commands: Commands,
    preferences: Res<Preferences>,
    font: Res<GameFont>,
    shown: Query<Entity, With<Pinned>>,
) {
    match (preferences.pins().is_empty(), shown.iter().next()) {
        (true, Some(entity)) => commands.entity(entity).despawn(),
        (false, None) => {
            let column = |column, justify| {
                (
                    column,
                    Text::default(),
                    font.sized(FontSize::Vh(2.0)),
                    TextColor(PAPER),
                    TextLayout::justify(justify),
                    Pickable::IGNORE,
                )
            };
            commands.spawn((
                Pinned,
                Pickable::IGNORE,
                GlobalZIndex(2),
                Node {
                    position_type: PositionType::Absolute,
                    left: vh(2.0),
                    bottom: vh(2.0),
                    padding: UiRect::axes(vh(1.4), vh(0.8)),
                    column_gap: vh(1.6),
                    border_radius: BorderRadius::all(vh(1.4)),
                    ..default()
                },
                BackgroundColor(BACK),
                children![
                    column(Column::Names, Justify::Left),
                    column(Column::Values, Justify::Right),
                ],
            ));
        }
        _ => {}
    }
}

fn write(
    preferences: Res<Preferences>,
    readings: Res<Readings>,
    cost: Res<Cost>,
    mut texts: Query<(&Column, &mut Text)>,
) {
    if texts.is_empty() {
        return;
    }
    let _cost = cost.measure();
    for (column, mut text) in &mut texts {
        let lines = preferences.pins().iter().map(|value| match column {
            Column::Names => value.name(),
            Column::Values => readings.get(*value).unwrap_or("–"),
        });
        let lines = lines.collect::<Vec<_>>().join("\n");
        if text.0 != lines {
            text.0 = lines;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::value::Value;
    use super::*;

    #[test]
    fn pinned_values_are_written_in_their_order() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Font>()
            .init_resource::<Preferences>()
            .init_resource::<Readings>()
            .init_resource::<Cost>()
            .add_plugins(plugin);
        let mut texts = |pins: &[Value]| {
            let world = app.world_mut();
            for value in pins {
                world.resource_mut::<Preferences>().toggle_pin(*value);
            }
            app.update();
            app.update();
            let world = app.world_mut();
            let mut texts = world.query::<&Text>();
            texts.iter(world).map(|t| t.0.clone()).collect::<Vec<_>>()
        };
        assert!(texts(&[]).is_empty());
        assert_eq!(
            texts(&[Value::Ping, Value::FrameRate]),
            ["Ping\nFPS", "–\n–"]
        );
        assert_eq!(texts(&[Value::Ping]), ["FPS", "–"]);
        assert!(texts(&[Value::FrameRate]).is_empty());
    }
}
