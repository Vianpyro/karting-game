//! Shows the volume for a moment when it changes.

use bevy::prelude::*;

use crate::paint::GameFont;
use crate::settings::{Settings, Volume};

const SHOWN: f32 = 1.5;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<GameFont>().add_systems(Update, show);
}

#[derive(Component)]
struct Label {
    left: f32,
}

fn show(
    mut commands: Commands,
    settings: Res<Settings>,
    font: Res<GameFont>,
    time: Res<Time<Real>>,
    mut before: Local<Option<Volume>>,
    mut labels: Query<(Entity, &mut Label)>,
) {
    for (entity, mut label) in &mut labels {
        label.left -= time.delta_secs();
        if label.left <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
    let now = settings.volume;
    if before.replace(now).is_none_or(|before| before == now) {
        return;
    }
    for (entity, _) in &labels {
        commands.entity(entity).try_despawn();
    }
    let palette = settings.theme().palette();
    commands.spawn((
        Label { left: SHOWN },
        GlobalZIndex(1),
        Node {
            position_type: PositionType::Absolute,
            bottom: vh(12.0),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(
            Node {
                padding: UiRect::axes(vh(2.4), vh(0.6)),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(palette.text),
            children![(
                Text::new((settings.texts().volume)(now.percent())),
                font.sized(FontSize::Vh(3.4)),
                TextColor(palette.ground),
            )],
        )],
    ));
}
