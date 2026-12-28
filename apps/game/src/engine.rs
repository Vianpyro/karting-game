//! Bevy as the game uses it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, mpsc};
use std::time::Duration;

use bevy::animation::AnimationPlugin;
use bevy::anti_alias::AntiAliasPlugin;
use bevy::app::{PluginGroupBuilder, TaskPoolOptions};
use bevy::ecs::schedule::{Schedules, SingleThreadedExecutor};
use bevy::pbr::PbrPlugin;
use bevy::post_process::PostProcessPlugin;
use bevy::prelude::*;
use bevy::render::batching::gpu_preprocessing::{GpuPreprocessingMode, GpuPreprocessingSupport};
use bevy::render::render_resource::PipelineCache;
use bevy::render::{
    ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems, init_gpu_resource,
};
use bevy::sprite_render::{SpriteAssetEvents, SpriteRenderPlugin, extract_sprite_events};
use bevy::tasks::{AsyncComputeTaskPool, TaskPool};

/// The longest that closing waits for the graphics driver.
const PATIENCE: Duration = Duration::from_secs(2);

/// The plugins of Bevy without those that work in every frame for nothing here.
pub fn plugins() -> PluginGroupBuilder {
    let mut tasks = TaskPoolOptions::default();
    // With one thread, Bevy goes through its objects at once instead of handing them out by few.
    tasks.compute.max_threads = 1;
    let plugins = DefaultPlugins
        .build()
        .set(TaskPoolPlugin {
            task_pool_options: tasks,
        })
        .set(PbrPlugin {
            use_gpu_instance_buffer_builder: false,
            ..default()
        })
        .disable::<AnimationPlugin>()
        .disable::<AntiAliasPlugin>()
        .disable::<PostProcessPlugin>()
        .disable::<SpriteRenderPlugin>()
        .add(ChangedImages)
        .add(PlacedByProcessor)
        .add(WatchedPictures)
        .add(OneByOne);
    #[cfg(feature = "workshop")]
    let plugins = plugins.add(ChosenOverlay);
    plugins
}

/// Leaves it to the workshop to say what the cameras show. Bevy tells every camera in each frame,
/// and panics when one goes away meanwhile.
#[cfg(feature = "workshop")]
struct ChosenOverlay;

#[cfg(feature = "workshop")]
impl Plugin for ChosenOverlay {
    fn build(&self, app: &mut App) {
        use bevy::dev_tools::render_debug::update_overlay;
        use bevy::ecs::schedule::ScheduleCleanupPolicy;

        let policy = ScheduleCleanupPolicy::RemoveSystemsOnly;
        if let Err(error) = app.remove_systems_in_set(Update, update_overlay, policy) {
            error!("the overlay of Bevy stays: {error}");
        }
    }
}

/// Waits for the pipelines being compiled, once the app is gone. The driver crashes when the process
/// ends while a thread is still inside it.
pub fn close() {
    if let Some(pool) = AsyncComputeTaskPool::try_get() {
        is_free(pool, PATIENCE);
    }
}

/// Whether every thread of the pool finished what it was doing within this time. Each one takes a
/// single task, since it waits there for all the others.
fn is_free(pool: &TaskPool, limit: Duration) -> bool {
    let together = Arc::new(Barrier::new(pool.thread_num()));
    let (free, freed) = mpsc::channel();
    for _ in 0..pool.thread_num() {
        let (together, free) = (together.clone(), free.clone());
        pool.spawn(async move {
            together.wait();
            let _ = free.send(());
        })
        .detach();
    }
    freed.recv_timeout(limit).is_ok()
}

/// Whether pictures are drawn with nothing missing. Bevy leaves out what still waits for its
/// pipeline.
#[derive(Clone, Default, Resource)]
pub(crate) struct Pictures(Arc<Drawn>);

#[derive(Default)]
struct Drawn {
    first: AtomicBool,
    last: AtomicBool,
}

impl Pictures {
    pub(crate) fn tell(&self, is_complete: bool) {
        self.0.last.store(is_complete, Ordering::Relaxed);
        self.0.first.fetch_or(is_complete, Ordering::Relaxed);
    }

    /// As the last picture was, which can be two frames old.
    pub(crate) fn are_complete(&self) -> bool {
        self.0.last.load(Ordering::Relaxed)
    }
}

/// Runs a system once the first screen is complete.
pub(crate) fn first_screen_is_drawn(pictures: Option<Res<Pictures>>) -> bool {
    pictures.is_some_and(|pictures| pictures.0.first.load(Ordering::Relaxed))
}

struct WatchedPictures;

impl Plugin for WatchedPictures {
    fn build(&self, app: &mut App) {
        let pictures = Pictures::default();
        app.insert_resource(pictures.clone());
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .insert_resource(pictures)
                .add_systems(Render, watch.after(RenderSystems::Render));
        }
    }
}

fn watch(pictures: Res<Pictures>, pipelines: Res<PipelineCache>) {
    let is_complete =
        pipelines.pipelines().next().is_some() && pipelines.waiting_pipelines().next().is_none();
    pictures.tell(is_complete);
}

/// The only part of the drawing of sprites that the interface needs.
struct ChangedImages;

impl Plugin for ChangedImages {
    fn build(&self, app: &mut App) {
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .init_resource::<SpriteAssetEvents>()
                .add_systems(ExtractSchedule, extract_sprite_events);
        }
    }
}

/// Works out where the objects of each view are before the graphics card draws them. Doing it on
/// the card takes more time on both sides, with 1,400 objects as with ten.
struct PlacedByProcessor;

impl Plugin for PlacedByProcessor {
    fn build(&self, app: &mut App) {
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(
                RenderStartup,
                (|mut support: ResMut<GpuPreprocessingSupport>| {
                    support.max_supported_mode = GpuPreprocessingMode::None;
                })
                .after(init_gpu_resource::<GpuPreprocessingSupport>),
            );
        }
    }
}

/// Runs the systems of each schedule one after the other. Most of them take less time than handing
/// them to another thread. The drawing still has its own thread, beside the game.
struct OneByOne;

impl Plugin for OneByOne {
    // Some schedules are missing until every plugin is added.
    fn build(&self, _: &mut App) {}

    fn finish(&self, app: &mut App) {
        run_one_by_one(app.world_mut());
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            run_one_by_one(render.world_mut());
            // Only this executor sends the creation of a window's surface to the main thread, where
            // macOS wants it.
            #[cfg(target_os = "macos")]
            render.edit_schedule(bevy::render::Render, |schedule| {
                schedule.set_executor(bevy::ecs::schedule::MultiThreadedExecutor::new());
            });
        }
    }
}

fn run_one_by_one(world: &mut World) {
    for (_, schedule) in world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(SingleThreadedExecutor::new());
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::mem::ManuallyDrop;
    use std::sync::Mutex;
    use std::thread::{self, ThreadId};
    use std::time::Instant;

    use bevy::camera::RenderTarget;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::render::render_resource::TextureFormat;
    use bevy::tasks::TaskPoolBuilder;

    use super::*;
    use crate::direct::tests::{PATIENCE, unseen};

    #[derive(Default, Resource)]
    struct Seen(Mutex<HashSet<ThreadId>>);

    #[test]
    fn systems_stay_on_the_thread_of_their_schedule() {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), OneByOne))
            .init_resource::<Seen>();
        for _ in 0..50 {
            app.add_systems(Update, |seen: Res<Seen>| {
                seen.0.lock().unwrap().insert(thread::current().id());
            });
        }
        app.finish();
        app.cleanup();
        app.update();
        let seen = app.world().resource::<Seen>().0.lock().unwrap();
        assert_eq!(*seen, HashSet::from([thread::current().id()]));
    }

    #[test]
    fn the_first_screen_is_drawn_once_its_pipelines_are_there() {
        let mut app = App::new();
        app.add_plugins(unseen(plugins()));
        app.finish();
        app.cleanup();
        let is_drawn = |app: &mut App| {
            let world = app.world_mut();
            world.run_system_once(first_screen_is_drawn).unwrap()
        };
        let render = app.sub_app_mut(RenderApp).world_mut();
        render.run_system_once(watch).unwrap();
        assert!(!is_drawn(&mut app));

        let picture = Image::new_target_texture(8, 8, TextureFormat::Rgba8UnormSrgb, None);
        let world = app.world_mut();
        let picture = world.resource_mut::<Assets<Image>>().add(picture);
        world.spawn((Camera3d::default(), RenderTarget::Image(picture.into())));
        let start = Instant::now();
        while !is_drawn(&mut app) {
            assert!(start.elapsed() < PATIENCE, "the screen is never complete");
            app.update();
        }
    }

    #[test]
    fn closing_waits_for_what_a_thread_is_doing() {
        let pool = AsyncComputeTaskPool::get_or_init(default);
        let (begin, begun) = mpsc::channel();
        let done = Arc::new(AtomicBool::new(false));
        let task = pool.spawn({
            let done = done.clone();
            async move {
                begin.send(()).unwrap();
                thread::sleep(Duration::from_millis(100));
                done.store(true, Ordering::Release);
            }
        });
        begun.recv().unwrap();
        drop(task);
        close();
        assert!(done.load(Ordering::Acquire));
    }

    #[test]
    fn closing_does_not_wait_for_ever() {
        // Dropped, it could end one thread while the other still waits for it.
        let pool = ManuallyDrop::new(TaskPoolBuilder::new().num_threads(2).build());
        let (end, ended) = mpsc::channel::<()>();
        pool.spawn(async move {
            let _ = ended.recv();
        })
        .detach();
        assert!(!is_free(&pool, Duration::from_millis(50)));
        drop(end);
    }
}
