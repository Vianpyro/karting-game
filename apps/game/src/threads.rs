//! Runs the systems of each schedule one after the other. Most of them take less time than handing
//! them to another thread. The drawing still has its own thread, beside the game.

use bevy::ecs::schedule::{Schedules, SingleThreadedExecutor};
use bevy::prelude::*;
use bevy::render::RenderApp;

/// The whole list of schedules is only known once every plugin is added.
pub struct OneByOne;

impl Plugin for OneByOne {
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
