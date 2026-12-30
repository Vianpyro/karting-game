//! What races are drawn from. It is prepared behind the menu, and kept from one race to the next.

use std::mem;
use std::sync::Arc;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on};
use track::{GRID_PLACES, Track, TrackError};

use crate::engine::Pictures;
use crate::on_screen::OnScreen;
use crate::race::Driving;
use crate::races::Projector;
use crate::scenery::{Plan, Shapes, Stock, silhouette};
use crate::settings::{Look, Settings};
use crate::sunlight::Shadows;
use crate::table::Table;
use crate::views::rehearsal;

/// A picture is known two frames after it is asked for, and shadows ask for their pipelines one frame
/// after the rest.
const REHEARSAL: u32 = 3;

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
    /// In the world, a part of its shapes in each frame. A camera already draws them under the
    /// menu, since a pipeline is only made for what is drawn.
    Delivering {
        key: SetKey,
        set: Entity,
        camera: Entity,
        shapes: Shapes,
    },
    /// Everything is drawn, until enough pictures in a row are complete.
    Rehearsing {
        key: SetKey,
        set: Entity,
        camera: Entity,
        complete: u32,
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
            | Self::Rehearsing { key, .. }
            | Self::Ready { key, .. }
            | Self::Unusable(key) => Some(key),
        }
    }

    fn set(&self) -> Option<Entity> {
        match self {
            Self::Delivering { set, .. }
            | Self::Rehearsing { set, .. }
            | Self::Ready { set, .. } => Some(*set),
            Self::Empty | Self::Preparing { .. } | Self::Unusable(_) => None,
        }
    }

    fn is_rehearsed(&self) -> bool {
        matches!(self, Self::Delivering { .. } | Self::Rehearsing { .. })
    }

    fn is_settled(&self) -> bool {
        matches!(self, Self::Empty | Self::Ready { .. } | Self::Unusable(_))
    }

    /// The set, and the track file it was made from.
    pub(crate) fn ready(&self) -> Option<(Entity, &str)> {
        match self {
            Self::Ready { key, set } => Some((*set, &key.track)),
            _ => None,
        }
    }

    /// Whether the race of the room has to wait for its set.
    pub(crate) fn holds_back(&self, table: &Table) -> bool {
        table.race().is_some() && !self.is_settled_for(table.track())
    }

    /// Whether nothing more is prepared for this track file.
    pub(crate) fn is_settled_for(&self, track: &str) -> bool {
        self.is_settled() && self.key().is_some_and(|key| *key.track == *track)
    }
}

#[derive(SystemParam)]
pub(crate) struct Builder<'w, 's> {
    commands: Commands<'w, 's>,
    stage: ResMut<'w, Stage>,
    settings: Res<'w, Settings>,
    stock: Stock<'w>,
    pictures: Option<Res<'w, Pictures>>,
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

    /// Whether [`Self::advance`] would neither wait nor cut the rehearsal short.
    fn can_advance(&mut self) -> bool {
        match &mut *self.stage {
            Stage::Preparing { work, .. } => work.is_finished() && self.stock.grains.are_done(),
            Stage::Delivering { .. } => true,
            Stage::Rehearsing { complete, .. } => {
                // Without a graphics card, there is no picture to wait for.
                let is_complete = self.pictures.as_ref().is_none_or(|p| p.are_complete());
                *complete = if is_complete { *complete + 1 } else { 0 };
                *complete >= REHEARSAL
            }
            Stage::Empty | Stage::Ready { .. } | Stage::Unusable(_) => false,
        }
    }

    fn advance(&mut self) {
        *self.stage = match mem::take(&mut *self.stage) {
            Stage::Preparing { key, work } => match block_on(work) {
                Ok(plan) => {
                    let (set, shapes, sample) = plan.raise(&mut self.commands, &mut self.stock);
                    let camera = self.commands.spawn((ChildOf(set), rehearsal())).id();
                    sample.show(&mut self.commands, camera);
                    Stage::Delivering {
                        key,
                        set,
                        camera,
                        shapes,
                    }
                }
                Err(e) => {
                    error!("the track cannot be drawn: {e}");
                    Stage::Unusable(key)
                }
            },
            Stage::Delivering {
                key,
                set,
                camera,
                mut shapes,
            } => {
                shapes.deliver_some(&mut self.stock.meshes, self.settings.rays());
                if shapes.are_delivered() {
                    Stage::Rehearsing {
                        key,
                        set,
                        camera,
                        complete: 0,
                    }
                } else {
                    Stage::Delivering {
                        key,
                        set,
                        camera,
                        shapes,
                    }
                }
            }
            Stage::Rehearsing {
                key, set, camera, ..
            } => {
                self.commands.entity(camera).despawn();
                Stage::Ready { key, set }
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

/// The track file that someone looks at in the menu. Its set takes the place of the next race's, until
/// that race is drawn.
#[derive(Default, Resource)]
pub(crate) struct Aimed(pub(crate) Option<Arc<str>>);

/// Behind the menu, without ever making it wait.
pub(crate) fn prepare(
    mut builder: Builder,
    table: Res<Table>,
    projector: Option<Res<Projector>>,
    aimed: Res<Aimed>,
) {
    let tape = projector.as_ref().and_then(|one| one.0.as_ref());
    let seen = tape.map(|tape| tape.source()).or(aimed.0.as_deref());
    let seen = seen.filter(|_| table.race().is_none() && !table.is_drawn());
    builder.ask(seen.unwrap_or(table.track()));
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

/// Shows the set with the race that is on screen, and all of it to the camera that rehearses.
pub(crate) fn unveil(
    stage: Res<Stage>,
    on_screen: OnScreen,
    shadows: Option<ResMut<Shadows>>,
    mut sets: Query<&mut Visibility>,
) {
    let Some(set) = stage.set() else { return };
    let karts: Vec<_> = match on_screen.seen() {
        Some(seen) => {
            let entrants = seen.race().entrants().entrants().iter();
            entrants.map(|one| silhouette(*one)).collect()
        }
        None if stage.is_rehearsed() => (0..GRID_PLACES).collect(),
        None => Vec::new(),
    };
    if let Ok(mut shown) = sets.get_mut(set) {
        shown.set_if_neq(if karts.is_empty() {
            Visibility::Hidden
        } else {
            Visibility::Visible
        });
    }
    if let Some(mut shadows) = shadows
        && shadows.seated() != karts
    {
        shadows.seat(karts);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use bevy::ecs::system::RunSystemOnce;
    use bevy::input::InputPlugin;
    use bevy::render::RenderApp;
    use bevy::render::render_resource::{CachedPipeline, PipelineCache};
    use bevy::render::storage::ShaderBuffer;
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use protocol::room::StageView;

    use super::*;
    use crate::choice::Steps;
    use crate::choice::tests::offer_of;
    use crate::devices::{Device, Half};
    use crate::direct::tests::{Shot, compare, develop, studio};
    use crate::lobby::preview::Stills;
    use crate::matter::Grains;
    use crate::particles::Particles;
    use crate::players::LocalPlayers;
    use crate::scenery::effects::Wisp;
    use crate::scenery::flames::Flame;
    use crate::scenery::{Model, seat_karts};
    use crate::seen_sounds::Sheet;
    use crate::settings::{Detail, Previews, SeenSounds, Theme};
    use crate::sunlight::Toy;
    use crate::sunlight::tests::smooth;
    use crate::table::Chance;
    use crate::{Screen, board, engine, hud, input_display, lobby, race, seen_sounds, views};

    const PATIENCE: Duration = Duration::from_secs(180);

    fn house(grains: Grains) -> World {
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<StandardMaterial>>();
        world.init_resource::<Assets<Toy>>();
        world.init_resource::<Assets<Particles>>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<ShaderBuffer>>();
        world.init_resource::<Settings>();
        world.init_resource::<Stage>();
        world.init_resource::<Aimed>();
        world.insert_resource(grains);
        world.insert_resource(Table::new(&offer_of(1, Steps::Skipped), Chance(1)).unwrap());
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
        table.bring(vec![sim::Player::default()]);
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
        assert_eq!(models(&mut world).len(), 10 * sim::Vehicle::ALL.len());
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
        assert!(
            delivered[0] == 0 && delivered.len() > 3 && delivered.is_sorted(),
            "{delivered:?}"
        );
        let mut shown = world.query::<&Mesh3d>();
        let all = world.resource::<Assets<Mesh>>();
        assert!(shown.iter(&world).all(|mesh| all.contains(&mesh.0)));
    }

    #[test]
    fn a_set_is_ready_once_enough_pictures_are_complete() {
        let mut world = house(Grains::done(Handle::default()));
        let pictures = Pictures::default();
        world.insert_resource(pictures.clone());
        let start = Instant::now();
        while !matches!(world.resource::<Stage>(), Stage::Rehearsing { .. }) {
            assert!(start.elapsed() < PATIENCE, "the shapes are not delivered");
            world.run_system_once(prepare).unwrap();
        }
        let cameras = |world: &mut World| world.query::<&Camera>().iter(world).count();
        assert_eq!(cameras(&mut world), 1);
        for is_complete in [false, true, true, false] {
            pictures.tell(is_complete);
            for _ in 1..REHEARSAL {
                world.run_system_once(prepare).unwrap();
                assert_eq!(set(&world), None);
            }
            pictures.tell(false);
            world.run_system_once(prepare).unwrap();
        }
        world.run_system_once(unveil).unwrap();
        assert_eq!(world.resource::<Shadows>().seated().len(), GRID_PLACES);

        pictures.tell(true);
        wait(&mut world);
        assert_eq!(cameras(&mut world), 0);
        world.run_system_once(unveil).unwrap();
        assert_eq!(world.resource::<Shadows>().seated().len(), 0);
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
        assert_eq!(
            models(&mut world).len(),
            10 * sim::Vehicle::ALL.len(),
            "only the last one is there"
        );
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
        assert_eq!(models(&mut world).len(), 10 * sim::Vehicle::ALL.len());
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
        assert!(matches!(race, StageView::Race(race) if race.grid.size().get() == karts));

        world.run_system_once(unveil).unwrap();
        world.run_system_once(seat_karts).unwrap();
        assert_eq!(world.get::<Visibility>(set), Some(&Visibility::Visible));
        assert_eq!(world.resource::<Shadows>().seated().len(), karts);
        let shown = models(&mut world);
        let is_shown = |shown: &&Visibility| **shown == Visibility::Inherited;
        assert_eq!(shown.iter().filter(is_shown).count(), karts);
        assert_eq!(shown.len(), 10 * sim::Vehicle::ALL.len());

        world.remove_resource::<Driving>();
        world.run_system_once(unveil).unwrap();
        assert_eq!(world.get::<Visibility>(set), Some(&Visibility::Hidden));
        assert_eq!(world.resource::<Shadows>().seated().len(), 0);
    }

    #[test]
    fn the_menu_stays_until_the_race_can_be_drawn() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, InputPlugin))
            .init_state::<Screen>()
            .init_resource::<Stage>()
            .init_resource::<Aimed>()
            .add_plugins(race::plugin);
        let mut players = app.world_mut().resource_mut::<LocalPlayers>();
        players.join(Device::Keyboard(Half::Left), sim::Wish::default());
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

    /// A whole game in this look, with its menu.
    fn game(shown: Look) -> App {
        let mut app = studio(engine::plugins());
        app.init_state::<Screen>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
            .insert_resource(Chance(1))
            .add_plugins((
                race::plugin,
                views::plugin,
                lobby::plugin,
                hud::plugin,
                board::plugin,
                input_display::plugin,
                seen_sounds::plugin,
            ));
        app.finish();
        app.cleanup();
        let world = app.world_mut();
        look(world, shown);
        let grains = world.resource_mut::<Assets<Image>>().add(smooth());
        world.insert_resource(Grains::done(grains));
        app
    }

    pub(crate) fn join(app: &mut App) {
        let players = app.world().resource::<LocalPlayers>().len();
        let device = match players {
            0 => Device::Keyboard(Half::Left),
            1 => Device::Keyboard(Half::Right),
            _ => Device::Gamepad(app.world_mut().spawn_empty().id()),
        };
        let mut players = app.world_mut().resource_mut::<LocalPlayers>();
        players.join(device, sim::Wish::default());
    }

    fn go_to(app: &mut App, screen: Screen) {
        let mut next = app.world_mut().resource_mut::<NextState<Screen>>();
        next.set(screen);
        app.update();
    }

    fn rehearse(app: &mut App) {
        let start = Instant::now();
        while set(app.world()).is_none() {
            assert!(start.elapsed() < PATIENCE, "the set is never ready");
            app.update();
        }
    }

    /// The start of a race, with a set prepared behind the menu or not.
    fn first_picture(is_prepared: bool) -> Shot {
        let mut app = game(Look::Flat);
        // Or the race would grow out of its tile.
        app.world_mut().resource_mut::<Settings>().previews = Previews::Still;
        join(&mut app);
        app.update();
        if is_prepared {
            rehearse(&mut app);
        }
        assert_eq!(set(app.world()).is_some(), is_prepared);
        go_to(&mut app, Screen::Race);
        develop(&mut app)
    }

    #[test]
    #[cfg_attr(
        target_os = "macos",
        ignore = "the virtual graphics card of the runners loses parts of a race"
    )]
    fn a_prepared_race_looks_like_one_built_at_once() {
        let prepared = first_picture(true);
        let mut colors: Vec<_> = prepared.pixels.chunks(4).collect();
        colors.sort_unstable();
        colors.dedup();
        assert!(colors.len() > 20, "nothing is shown: {}", colors.len());
        compare(&prepared, &first_picture(false));
    }

    #[test]
    fn the_menu_hides_the_rehearsal() {
        let mut app = game(Look::Night);
        let key = SetKey {
            track: app.world().resource::<Table>().track().into(),
            look: Look::Night,
        };
        app.insert_resource(Stage::Unusable(key));
        let menu = develop(&mut app);
        assert!(app.world().resource::<Stage>().set().is_none());

        let mut app = game(Look::Night);
        app.add_systems(First, |mut stage: ResMut<Stage>| {
            if let Stage::Rehearsing { complete, .. } = &mut *stage {
                *complete = 0;
            }
        });
        let start = Instant::now();
        while !matches!(app.world().resource::<Stage>(), Stage::Rehearsing { .. }) {
            assert!(start.elapsed() < PATIENCE, "the shapes are not delivered");
            app.update();
        }
        let rehearsing = develop(&mut app);
        assert!(app.world().resource::<Stage>().is_rehearsed());
        assert!(rehearsing.passes.contains(&"views"), "nothing is drawn");
        compare(&rehearsing, &menu);
    }

    pub(crate) fn pipelines(app: &App) -> Vec<String> {
        let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
        let label = |pipeline: &CachedPipeline| format!("{:?}", pipeline.descriptor);
        cache.pipelines().map(label).collect()
    }

    fn is_seen<Part: Component>(app: &mut App) -> bool {
        let world = app.world_mut();
        let mut parts = world.query_filtered::<&ViewVisibility, With<Part>>();
        parts.iter(world).any(|part| part.get())
    }

    fn check_pipelines(look: Look) {
        /// The longest that a race accepts. A software renderer takes 0.4 s for a frame.
        const FRAME: Duration = Duration::from_millis(250);
        let mut app = game(look);
        app.world_mut().resource_mut::<Settings>().seen_sounds = SeenSounds::All;
        rehearse(&mut app);
        // The tiles have their own shaders, which come right after.
        let start = Instant::now();
        while !app.world().resource::<Stills>().are_taken() {
            assert!(start.elapsed() < PATIENCE, "no picture is taken");
            app.update();
        }
        let ready = pipelines(&app).len();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(FRAME));
        let mut table = app.world_mut().resource_mut::<Table>();
        table.govern(sim::Governance::Host);
        let mut seen = [false; 3];
        for (views, until) in [(1, 5.0), (2, f32::MIN), (GRID_PLACES, f32::MIN)] {
            while app.world().resource::<LocalPlayers>().len() < views {
                join(&mut app);
            }
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(KeyCode::KeyA);
            keys.press(KeyCode::Space);
            go_to(&mut app, Screen::Race);
            let mut frames = 0;
            while frames < 5 || app.world().resource::<Driving>().race().clock() < until {
                app.update();
                frames += 1;
                seen[0] |= is_seen::<Flame>(&mut app);
                seen[1] |= is_seen::<Wisp>(&mut app);
                seen[2] |= is_seen::<Sheet>(&mut app);
            }
            assert_eq!(pipelines(&app)[ready..], [""; 0], "with {views} views");
            go_to(&mut app, Screen::Lobby);
        }
        assert_eq!(seen, [true; 3], "the race did not show everything");
    }

    #[test]
    fn a_ready_race_has_its_pipelines_in_the_workshop() {
        check_pipelines(Look::Workshop);
    }

    #[test]
    fn a_ready_race_has_its_pipelines_by_night() {
        check_pipelines(Look::Night);
    }

    #[test]
    fn a_ready_race_has_its_pipelines_in_flat_colours() {
        check_pipelines(Look::Flat);
    }
}
