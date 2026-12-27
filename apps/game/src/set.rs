//! What races are drawn from. It is prepared behind the menu, and kept from one race to the next.

use std::mem;
use std::sync::Arc;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on};
use track::{Track, TrackError};

use crate::race::Driving;
use crate::scenery::{Plan, Shapes, Stock};
use crate::settings::{Look, Settings};
use crate::sunlight::Shadows;
use crate::table::Table;

/// Two equal keys give the same set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetKey {
    /// The track file.
    track: Arc<str>,
    look: Look,
}

/// There is one set at most. Its [`Shadows`] exist from its delivery on.
#[derive(Default, Resource)]
pub(crate) enum Stage {
    #[default]
    Empty,
    Preparing {
        key: SetKey,
        work: Task<Result<Plan, TrackError>>,
    },
    /// In the world, a part of its shapes in each frame.
    Delivering {
        key: SetKey,
        set: Entity,
        shapes: Shapes,
    },
    Ready {
        key: SetKey,
        set: Entity,
    },
    /// No set comes from this track. The race that asks for it tells why.
    Unusable(SetKey),
}

impl Stage {
    fn key(&self) -> Option<&SetKey> {
        match self {
            Self::Empty => None,
            Self::Preparing { key, .. }
            | Self::Delivering { key, .. }
            | Self::Ready { key, .. }
            | Self::Unusable(key) => Some(key),
        }
    }

    fn set(&self) -> Option<Entity> {
        match self {
            Self::Delivering { set, .. } | Self::Ready { set, .. } => Some(*set),
            Self::Empty | Self::Preparing { .. } | Self::Unusable(_) => None,
        }
    }

    fn is_settled(&self) -> bool {
        matches!(self, Self::Empty | Self::Ready { .. } | Self::Unusable(_))
    }

    /// Whether the race of the room has to wait for its set.
    pub(crate) fn holds_back(&self, table: &Table) -> bool {
        let is_for_it = self.key().is_some_and(|key| *key.track == *table.track());
        table.race().is_some() && !(self.is_settled() && is_for_it)
    }
}

#[derive(SystemParam)]
pub(crate) struct Builder<'w, 's> {
    commands: Commands<'w, 's>,
    stage: ResMut<'w, Stage>,
    settings: Res<'w, Settings>,
    stock: Stock<'w>,
}

impl Builder<'_, '_> {
    /// Starts another set, unless this one is there or on its way. What was begun for another key
    /// is dropped.
    fn ask(&mut self, track: &str) {
        let look = self.settings.look();
        let known = self.stage.key();
        if known.is_some_and(|key| *key.track == *track && key.look == look) {
            return;
        }
        if let Some(set) = self.stage.set() {
            self.commands.entity(set).despawn();
            self.commands.remove_resource::<Shadows>();
        }
        let track: Arc<str> = track.into();
        let source = track.clone();
        let work = async move { Ok(Plan::new(Track::parse(&source)?, look).await) };
        *self.stage = Stage::Preparing {
            key: SetKey { track, look },
            work: AsyncComputeTaskPool::get_or_init(default).spawn(work),
        };
    }

    /// Whether [`Self::advance`] would not wait.
    fn can_advance(&self) -> bool {
        match &*self.stage {
            Stage::Preparing { work, .. } => work.is_finished() && self.stock.grains.are_done(),
            Stage::Delivering { .. } => true,
            Stage::Empty | Stage::Ready { .. } | Stage::Unusable(_) => false,
        }
    }

    fn advance(&mut self) {
        *self.stage = match mem::take(&mut *self.stage) {
            Stage::Preparing { key, work } => match block_on(work) {
                Ok(plan) => {
                    let (set, shapes) = plan.raise(&mut self.commands, &mut self.stock);
                    Stage::Delivering { key, set, shapes }
                }
                Err(e) => {
                    error!("the track cannot be drawn: {e}");
                    Stage::Unusable(key)
                }
            },
            Stage::Delivering {
                key,
                set,
                mut shapes,
            } => {
                shapes.deliver_some(&mut self.stock.meshes);
                if shapes.are_delivered() {
                    Stage::Ready { key, set }
                } else {
                    Stage::Delivering { key, set, shapes }
                }
            }
            settled => settled,
        };
    }

    fn finish(&mut self) {
        while !self.stage.is_settled() {
            self.advance();
        }
    }
}

/// Behind the menu, without ever making it wait.
pub(crate) fn prepare(mut builder: Builder, table: Res<Table>) {
    builder.ask(table.track());
    if builder.can_advance() {
        builder.advance();
    }
}

/// During a race, which has nothing to show without its set. It only waits when the look changes,
/// or when something else than the room began the race.
pub(crate) fn complete(mut builder: Builder, driving: Res<Driving>) {
    builder.ask(driving.source());
    builder.finish();
}

/// Shows the set during a race only.
pub(crate) fn unveil(
    stage: Res<Stage>,
    driving: Option<Res<Driving>>,
    shadows: Option<ResMut<Shadows>>,
    mut sets: Query<&mut Visibility>,
) {
    let Some(set) = stage.set() else { return };
    let karts = driving.map_or(0, |driving| driving.race().grid().get());
    if let Ok(mut shown) = sets.get_mut(set) {
        shown.set_if_neq(if karts > 0 {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
    if let Some(mut shadows) = shadows
        && shadows.karts() != karts
    {
        shadows.seat(karts);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use bevy::ecs::system::RunSystemOnce;
    use bevy::input::InputPlugin;
    use bevy::render::storage::ShaderBuffer;
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use protocol::room::StageView;

    use super::*;
    use crate::devices::{Device, Half};
    use crate::direct::tests::{Shot, compare, develop, studio};
    use crate::matter::Grains;
    use crate::players::LocalPlayers;
    use crate::scenery::{Model, seat_karts};
    use crate::settings::{Detail, Theme};
    use crate::sunlight::Toy;
    use crate::sunlight::tests::smooth;
    use crate::{Screen, engine, race, views};

    const PATIENCE: Duration = Duration::from_secs(60);

    fn house(grains: Grains) -> World {
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<StandardMaterial>>();
        world.init_resource::<Assets<Toy>>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<ShaderBuffer>>();
        world.init_resource::<Settings>();
        world.init_resource::<Stage>();
        world.insert_resource(grains);
        world.insert_resource(Table::new().unwrap());
        look(&mut world, Look::Flat);
        world
    }

    fn look(world: &mut World, look: Look) {
        let theme = match look {
            Look::Night => Theme::Dark,
            Look::Workshop | Look::Flat => Theme::Light,
        };
        let mut settings = Settings::default().in_theme(theme);
        if look == Look::Flat {
            settings.detail = Detail::Plain;
        }
        world.insert_resource(settings);
        assert_eq!(world.resource::<Settings>().look(), look);
    }

    fn set(world: &World) -> Option<Entity> {
        let stage = world.resource::<Stage>();
        stage.set().filter(|_| stage.is_settled())
    }

    /// As many frames of the menu as it takes.
    fn wait(world: &mut World) -> Entity {
        let start = Instant::now();
        loop {
            world.run_system_once(prepare).unwrap();
            if let Some(set) = set(world) {
                return set;
            }
            assert!(start.elapsed() < PATIENCE, "the set is never ready");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn start(world: &mut World) {
        let mut table = world.resource_mut::<Table>();
        table.bring(1);
        table.start();
        table.refresh();
    }

    fn drive(world: &mut World) {
        start(world);
        let race = world.resource::<Table>().race().unwrap();
        let driving = Driving::live(race, true).unwrap();
        world.insert_resource(driving);
    }

    fn is_held_back(world: &World) -> bool {
        let table = world.resource::<Table>();
        world.resource::<Stage>().holds_back(table)
    }

    fn models(world: &mut World) -> Vec<Visibility> {
        let mut models = world.query::<(&Model, &Visibility)>();
        models.iter(world).map(|(_, shown)| *shown).collect()
    }

    #[test]
    fn the_menu_goes_on_while_a_set_is_prepared() {
        let mut world = house(Grains::done(Handle::default()));
        world.run_system_once(prepare).unwrap();
        assert!(matches!(world.resource::<Stage>(), Stage::Preparing { .. }));
        assert!(!world.contains_resource::<Shadows>());
        let set = wait(&mut world);
        assert!(world.contains_resource::<Shadows>());
        assert_eq!(world.get::<Visibility>(set), Some(&Visibility::Hidden));
        assert_eq!(models(&mut world).len(), 10);
    }

    #[test]
    fn a_race_that_starts_early_waits_for_its_set() {
        let mut world = house(Grains::done(Handle::default()));
        assert!(!is_held_back(&world), "no race has started");
        start(&mut world);
        assert!(is_held_back(&world));
        world.run_system_once(prepare).unwrap();
        assert!(is_held_back(&world));
        wait(&mut world);
        assert!(!is_held_back(&world));

        let mut other = world.resource_mut::<Stage>();
        if let Stage::Ready { key, .. } = &mut *other {
            key.track = "another".into();
        }
        assert!(is_held_back(&world), "this set is for another track");
    }

    #[test]
    fn a_set_waits_for_the_textures() {
        let mut world = house(Grains::later());
        world.run_system_once(prepare).unwrap();
        let start = Instant::now();
        while !matches!(world.resource::<Stage>(), Stage::Preparing { work, .. } if work.is_finished())
        {
            assert!(start.elapsed() < PATIENCE, "the set is never prepared");
            thread::sleep(Duration::from_millis(1));
        }
        world.run_system_once(prepare).unwrap();
        assert!(matches!(world.resource::<Stage>(), Stage::Preparing { .. }));
        world.insert_resource(Grains::done(Handle::default()));
        wait(&mut world);
    }

    #[test]
    fn a_set_is_delivered_in_several_frames() {
        let mut world = house(Grains::done(Handle::default()));
        let mut delivered = Vec::new();
        while set(&world).is_none() {
            world.run_system_once(prepare).unwrap();
            assert!(!is_held_back(&world), "no race has started");
            if matches!(world.resource::<Stage>(), Stage::Delivering { .. }) {
                delivered.push(world.resource::<Assets<Mesh>>().len());
            }
            thread::sleep(Duration::from_millis(1));
        }
        let all = world.resource::<Assets<Mesh>>();
        delivered.push(all.len());
        assert_eq!(delivered[..2], [0, 1], "the scenery goes alone");
        assert!(
            delivered.len() > 3 && delivered.is_sorted(),
            "{delivered:?}"
        );
        let mut shown = world.query::<&Mesh3d>();
        let all = world.resource::<Assets<Mesh>>();
        assert!(shown.iter(&world).all(|mesh| all.contains(&mesh.0)));
    }

    #[test]
    fn a_set_serves_until_the_look_changes() {
        let mut world = house(Grains::done(Handle::default()));
        let first = wait(&mut world);
        assert_eq!(wait(&mut world), first);

        look(&mut world, Look::Workshop);
        world.run_system_once(prepare).unwrap();
        assert!(world.get_entity(first).is_err());
        assert!(!world.contains_resource::<Shadows>());
        assert!(models(&mut world).is_empty());
        look(&mut world, Look::Night);
        world.run_system_once(prepare).unwrap();
        look(&mut world, Look::Flat);
        wait(&mut world);
        let key = world.resource::<Stage>().key().cloned();
        assert_eq!(key.map(|key| key.look), Some(Look::Flat));
        assert_eq!(models(&mut world).len(), 10, "only the last one is there");
    }

    #[test]
    fn a_race_begun_without_a_set_gets_it_at_once() {
        let mut world = house(Grains::done(Handle::default()));
        drive(&mut world);
        world.run_system_once(complete).unwrap();
        let first = set(&world).unwrap();
        world.run_system_once(complete).unwrap();
        assert_eq!(set(&world), Some(first));
        look(&mut world, Look::Night);
        world.run_system_once(complete).unwrap();
        assert!(set(&world).is_some_and(|set| set != first));
        assert_eq!(models(&mut world).len(), 10);
    }

    #[test]
    fn a_track_that_cannot_be_read_holds_nobody_back() {
        let mut world = house(Grains::done(Handle::default()));
        let build = |mut builder: Builder| {
            builder.ask("nothing");
            builder.finish();
        };
        world.run_system_once(build).unwrap();
        assert!(matches!(world.resource::<Stage>(), Stage::Unusable(_)));

        start(&mut world);
        assert!(is_held_back(&world), "the track of the room is another one");
        let track = world.resource::<Table>().track().into();
        *world.resource_mut::<Stage>() = Stage::Unusable(SetKey {
            track,
            look: Look::Flat,
        });
        assert!(!is_held_back(&world));
    }

    #[test]
    fn the_karts_that_race_are_shown_during_the_race() {
        let mut world = house(Grains::done(Handle::default()));
        let karts = 3;
        let mut table = world.resource_mut::<Table>();
        while table.view().unwrap().grid.get() > karts {
            table.resize(-1);
            table.refresh();
        }
        let set = wait(&mut world);
        drive(&mut world);
        let race = world.resource::<Table>().view().unwrap().stage.clone();
        assert!(matches!(race, StageView::Race(race) if race.grid.get() == karts));

        world.run_system_once(unveil).unwrap();
        world.run_system_once(seat_karts).unwrap();
        assert_eq!(world.get::<Visibility>(set), Some(&Visibility::Visible));
        assert_eq!(world.resource::<Shadows>().karts(), karts);
        let shown = models(&mut world);
        let is_shown = |shown: &&Visibility| **shown == Visibility::Inherited;
        assert_eq!(shown.iter().filter(is_shown).count(), karts);
        assert_eq!(shown.len(), 10);

        world.remove_resource::<Driving>();
        world.run_system_once(unveil).unwrap();
        assert_eq!(world.get::<Visibility>(set), Some(&Visibility::Hidden));
        assert_eq!(world.resource::<Shadows>().karts(), 0);
    }

    #[test]
    fn the_menu_stays_until_the_race_can_be_drawn() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, InputPlugin))
            .init_state::<Screen>()
            .init_resource::<Stage>()
            .add_plugins(race::plugin);
        let mut players = app.world_mut().resource_mut::<LocalPlayers>();
        players.toggle(Device::Keyboard(Half::Left));
        app.update();
        start(app.world_mut());
        for _ in 0..5 {
            app.update();
        }
        let screen = |app: &App| *app.world().resource::<State<Screen>>().get();
        assert_eq!(screen(&app), Screen::Lobby);
        let key = SetKey {
            track: app.world().resource::<Table>().track().into(),
            look: Look::Flat,
        };
        app.insert_resource(Stage::Unusable(key));
        app.update();
        app.update();
        assert_eq!(screen(&app), Screen::Race);
    }

    /// The start of a race, with a set prepared behind the menu or not.
    fn first_picture(is_prepared: bool) -> Shot {
        let mut app = studio(engine::plugins());
        app.init_state::<Screen>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
            .add_plugins((race::plugin, views::plugin));
        app.finish();
        app.cleanup();
        let world = app.world_mut();
        look(world, Look::Flat);
        let grains = world.resource_mut::<Assets<Image>>().add(smooth());
        world.insert_resource(Grains::done(grains));
        let mut players = world.resource_mut::<LocalPlayers>();
        players.toggle(Device::Keyboard(Half::Left));
        app.update();
        if is_prepared {
            wait(app.world_mut());
            for _ in 0..5 {
                app.update();
            }
        }
        assert_eq!(set(app.world()).is_some(), is_prepared);
        let mut next = app.world_mut().resource_mut::<NextState<Screen>>();
        next.set(Screen::Race);
        app.update();
        develop(&mut app)
    }

    #[test]
    fn a_prepared_race_looks_like_one_built_at_once() {
        let prepared = first_picture(true);
        let mut colors: Vec<_> = prepared.pixels.chunks(4).collect();
        colors.sort_unstable();
        colors.dedup();
        assert!(colors.len() > 20, "nothing is shown: {}", colors.len());
        compare(&prepared, &first_picture(false));
    }
}
