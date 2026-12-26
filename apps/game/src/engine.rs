//! Bevy as the game uses it.

use bevy::animation::AnimationPlugin;
use bevy::anti_alias::AntiAliasPlugin;
use bevy::app::{PluginGroupBuilder, TaskPoolOptions};
use bevy::ecs::schedule::{Schedules, SingleThreadedExecutor};
use bevy::pbr::PbrPlugin;
use bevy::post_process::PostProcessPlugin;
use bevy::prelude::*;
use bevy::render::batching::gpu_preprocessing::{GpuPreprocessingMode, GpuPreprocessingSupport};
use bevy::render::{ExtractSchedule, RenderApp, RenderStartup, init_gpu_resource};
use bevy::sprite_render::{SpriteAssetEvents, SpriteRenderPlugin, extract_sprite_events};

/// The plugins of Bevy without those that work in every frame for nothing here.
pub fn plugins() -> PluginGroupBuilder {
    let mut tasks = TaskPoolOptions::default();
    // With one thread, Bevy goes through its objects at once instead of handing them out by few.
    tasks.compute.max_threads = 1;
    DefaultPlugins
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
        .add(OneByOne)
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
    use std::sync::Mutex;
    use std::thread::{self, ThreadId};

    use super::*;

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
}
