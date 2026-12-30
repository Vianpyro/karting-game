//! What players do with a race that they see again.

use bevy::prelude::*;
use input::Button;
use sim::TICKS_PER_SECOND;

use crate::Screen;
use crate::devices::Devices;
use crate::paint::PAPER;
use crate::race::{Advance, Driving, Inputs, ReadInputs, Show};
use crate::spectate::Coverage;
use crate::texts::Texts;
use crate::views::{self, View};

/// How far one press goes.
const JUMP: i64 = 5 * TICKS_PER_SECOND as i64;
/// Ticks between two jumps while the way is held.
const AGAIN: u32 = TICKS_PER_SECOND * 2 / 5;
/// How far a stick is pushed to jump.
const PUSHED: f32 = 0.6;
/// Ticks for which the keys are told, then for which the end stays.
const HELP: u32 = 8 * TICKS_PER_SECOND;
const END: u32 = 3 * TICKS_PER_SECOND;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Race), open.in_set(Show).after(views::spawn))
        .add_systems(OnExit(Screen::Race), |mut commands: Commands| {
            commands.remove_resource::<Reel>();
        })
        .add_systems(
            FixedUpdate,
            turn.after(ReadInputs)
                .before(Advance)
                .run_if(resource_exists::<Reel>.and_then(resource_exists::<Coverage>)),
        )
        .add_systems(Update, tell.run_if(resource_exists::<Reel>));
}

/// The controls of a race that is seen again. Their time is that of whoever watches.
#[derive(Debug, Resource)]
pub(crate) struct Reel {
    age: u32,
    /// Ticks since the end was reached.
    over: u32,
    drift: Button,
    /// The way that is held, and the ticks before it jumps again.
    way: Option<(i64, u32)>,
}

impl Reel {
    fn new() -> Self {
        Self {
            age: 0,
            over: 0,
            // Whatever was held in the menu has to be let go first.
            drift: Button::Down,
            way: None,
        }
    }

    /// The keys, for as long as it takes to read them.
    pub(crate) fn help(&self, texts: &Texts) -> &'static str {
        if self.age < HELP { texts.film } else { "" }
    }

    /// How far to jump now.
    fn hold(&mut self, way: i64) -> Option<i64> {
        let (jump, held) = match (way, self.way) {
            (0, _) => (None, None),
            (way, Some((before, left @ 1..))) if way == before => (None, Some((way, left - 1))),
            (way, _) => (Some(way * JUMP), Some((way, AGAIN))),
        };
        self.way = held;
        jump
    }
}

/// How much of the race is seen.
#[derive(Component)]
struct Progress;

fn open(mut commands: Commands, driving: Res<Driving>, views: Query<Entity, Added<View>>) {
    if driving.playback().is_none() {
        return;
    }
    commands.insert_resource(Reel::new());
    for camera in &views {
        let line = Node {
            position_type: PositionType::Absolute,
            bottom: px(0),
            width: percent(100),
            height: vh(0.9),
            ..default()
        };
        let seen = Node {
            width: percent(0),
            height: percent(100),
            ..default()
        };
        commands.spawn((
            DespawnOnExit(Screen::Race),
            UiTargetCamera(camera),
            line,
            BackgroundColor(Color::BLACK.with_alpha(0.4)),
            children![(Progress, seen, BackgroundColor(PAPER))],
        ));
    }
}

fn turn(
    devices: Devices,
    inputs: Res<Inputs>,
    mut reel: ResMut<Reel>,
    mut driving: ResMut<Driving>,
    mut coverage: ResMut<Coverage>,
    mut next: ResMut<NextState<Screen>>,
) {
    let (mut way, mut drift) = (0, Button::Up);
    for asked in devices.read_all().chain(inputs.0.iter().copied().flatten()) {
        if asked.steer.get().abs() > PUSHED {
            way = asked.steer.get().signum() as i64;
        }
        if asked.drift == Button::Down {
            drift = Button::Down;
        }
    }
    if let Some(ticks) = reel.hold(way) {
        driving.wind(ticks);
        coverage.start_again();
    }
    if (std::mem::replace(&mut reel.drift, drift), drift) == (Button::Up, Button::Down) {
        coverage.change_eye();
    }
    reel.age += 1;
    let is_over = driving
        .playback()
        .is_some_and(|playback| playback.is_over());
    reel.over = if is_over { reel.over + 1 } else { 0 };
    if reel.over == END {
        next.set(Screen::Lobby);
    }
}

fn tell(driving: Res<Driving>, mut lines: Query<&mut Node, With<Progress>>) {
    let Some(playback) = driving.playback() else {
        return;
    };
    let last = playback.tape().last().count().max(1);
    let seen = playback.race().tick().count() as f32 / last as f32;
    for mut line in &mut lines {
        line.width = percent(100.0 * seen);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use bevy::input::InputPlugin;
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use replay::{Setup, Tape};
    use sim::{GridSize, KartId, Tuning};

    use super::*;
    use crate::choice::Steps;
    use crate::choice::tests::offer_of;
    use crate::race;
    use crate::races::Projector;
    use crate::spectate;
    use crate::table::{Chance, Table};
    use crate::views::Sight;

    /// Half a minute of two players and a bot.
    fn tape() -> Tape {
        let house = include_str!("../../../tracks/house.toml");
        let setup = Setup::new(
            house,
            GridSize::new(3).unwrap(),
            Tuning::default(),
            sim::Items::PutAway,
        )
        .unwrap();
        let (mut race, mut tape) = (setup.race(), Tape::new(&setup, 0..2));
        for _ in 0..30 * TICKS_PER_SECOND {
            let asked = bots::complete(&race, &[]);
            let events = race.step(|kart| asked[kart.index()]);
            tape.watch(&race, &asked, &events);
        }
        tape
    }

    fn cinema() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, InputPlugin))
            .init_state::<Screen>()
            .insert_resource(offer_of(1, Steps::OnlyChoices))
            .insert_resource(Chance(1))
            .insert_resource(TimeUpdateStrategy::ManualDuration(
                Duration::from_secs(1) / TICKS_PER_SECOND,
            ))
            .insert_resource(Projector(Some(Arc::new(tape()))))
            .add_plugins((race::plugin, spectate::plugin, plugin))
            .add_systems(OnEnter(Screen::Race), views::spawn.in_set(Show));
        app.finish();
        app.cleanup();
        app.update();
        let mut next = app.world_mut().resource_mut::<NextState<Screen>>();
        next.set(Screen::Race);
        run(&mut app, 2);
        app
    }

    fn run(app: &mut App, ticks: usize) {
        (0..ticks).for_each(|_| app.update());
    }

    fn tick(app: &App) -> i64 {
        app.world().resource::<Driving>().tick() as i64
    }

    fn sight(app: &mut App) -> (KartId, Sight) {
        let view = app.world_mut().query::<&View>().single(app.world());
        let view = view.unwrap();
        (view.kart, view.sight)
    }

    fn press(app: &mut App, key: KeyCode, ticks: usize) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(key);
        run(app, ticks);
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        run(app, 2);
    }

    #[test]
    fn a_race_is_seen_again_and_wound() {
        let mut app = cinema();
        let race = app.world().resource::<Driving>();
        assert!(race.playback().is_some());
        assert_eq!((race.id(), race.views()), (None, 0..1));
        assert!(app.world().resource::<Table>().race().is_none());
        run(&mut app, 600);
        let before = tick(&app);
        assert!((590..=602).contains(&before), "{before}");

        press(&mut app, KeyCode::ArrowRight, 10);
        assert_eq!(tick(&app) - before, JUMP + 12);
        let before = tick(&app);
        press(&mut app, KeyCode::ArrowLeft, 60);
        assert_eq!(tick(&app) - before, 62 - 2 * JUMP, "it goes on");
        press(&mut app, KeyCode::ArrowLeft, 200);
        assert!(tick(&app) < 100, "there is nothing before the start");
    }

    #[test]
    fn the_drift_button_goes_from_the_cameras_to_each_player() {
        let mut app = cinema();
        run(&mut app, 240);
        let (own, filmed) = sight(&mut app);
        assert!(matches!(filmed, Sight::Film(_)), "{filmed:?}");
        let grid = GridSize::new(3).unwrap();
        press(&mut app, KeyCode::Space, 30);
        assert_eq!(sight(&mut app), (own, Sight::Own));
        press(&mut app, KeyCode::Space, 30);
        assert_eq!(sight(&mut app).1, Sight::Film(grid.kart(1).unwrap()));
        press(&mut app, KeyCode::Space, 240);
        assert!(app.world().resource::<Table>().race().is_none());
        assert!(matches!(sight(&mut app).1, Sight::Film(_)));
    }

    #[test]
    fn the_menu_comes_back_after_the_end() {
        let mut app = cinema();
        for _ in 0..6 {
            press(&mut app, KeyCode::ArrowRight, 1);
        }
        let playback = |app: &App| {
            let driving = app.world().get_resource::<Driving>()?;
            Some(driving.playback()?.is_over())
        };
        assert_eq!(playback(&app), Some(true));
        run(&mut app, END as usize - 10);
        assert_eq!(playback(&app), Some(true), "the end is seen");
        run(&mut app, 20);
        assert_eq!(playback(&app), None);
        assert_eq!(
            *app.world().resource::<State<Screen>>().get(),
            Screen::Lobby
        );
        assert!(!app.world().contains_resource::<Reel>());
    }
}
