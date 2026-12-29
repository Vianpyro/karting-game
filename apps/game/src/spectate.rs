//! Shows the race of the others, through automatic cameras, to whoever has finished theirs.

use bevy::prelude::*;
use director::Broadcast;
use sim::{KartId, Race};
use sound::Space;

use crate::Screen;
use crate::race::{Advance, Driving, Show};
use crate::table::{self, Table};
use crate::views::{Arrange, Chase, Sight, View};

/// Seconds for which a player reads their result first.
const RESULT: f32 = 3.0;

pub fn plugin(app: &mut App) {
    app.init_resource::<Picture>()
        .add_systems(
            OnEnter(Screen::Race),
            open.in_set(Show).run_if(resource_exists::<Table>),
        )
        .add_systems(OnExit(Screen::Race), close)
        .add_systems(
            FixedUpdate,
            film.after(Advance)
                .run_if(resource_exists::<Driving>.and_then(resource_exists::<Coverage>)),
        )
        .add_systems(
            Update,
            turn.before(Arrange)
                .run_if(resource_exists::<Driving>.and_then(resource_exists::<Coverage>)),
        );
}

/// How the views of this station share the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource)]
pub(crate) enum Picture {
    #[default]
    Split,
    /// Everybody here watches the same thing.
    Whole,
}

#[derive(Resource)]
struct Coverage {
    /// The karts that somebody drives, here or on another station.
    players: Vec<KartId>,
    space: Space,
    /// From the moment somebody here finishes.
    broadcast: Option<Broadcast>,
}

fn open(mut commands: Commands, driving: Res<Driving>, table: Res<Table>) {
    let race = driving.race();
    let players = table.view().map_or(0, table::players);
    commands.insert_resource(Coverage {
        players: race.grid().karts().take(players).collect(),
        space: Space::new(shapes::solids(race.track())),
        broadcast: None,
    });
}

fn close(mut commands: Commands, mut picture: ResMut<Picture>) {
    commands.remove_resource::<Coverage>();
    picture.set_if_neq(Picture::Split);
}

/// Seconds since a kart finished, if it did.
fn rest(race: &Race, kart: KartId) -> Option<f32> {
    let finished = race.kart(kart)?.finished()?;
    Some(race.tick().seconds_since(finished))
}

fn film(driving: Res<Driving>, mut coverage: ResMut<Coverage>) {
    let race = driving.race();
    let mut here = race.grid().karts().filter(|kart| {
        // Nobody finishes a workshop.
        driving.id().is_some() && driving.views().contains(&kart.index())
    });
    let Coverage {
        players,
        space,
        broadcast,
    } = &mut *coverage;
    if here.any(|kart| rest(race, kart).is_some()) {
        let broadcast = broadcast.get_or_insert_with(|| Broadcast::new(race));
        broadcast.follow(race, players, |from, to| space.is_clear(from, to));
    } else {
        *broadcast = None;
    }
}

fn turn(
    driving: Res<Driving>,
    coverage: Res<Coverage>,
    mut picture: ResMut<Picture>,
    mut views: Query<(&mut View, &mut Chase)>,
) {
    let race = driving.race();
    let broadcast = coverage.broadcast.as_ref();
    let shot = broadcast.and_then(|broadcast| broadcast.shot());
    let mut shared = Picture::Whole;
    for (mut view, mut chase) in &mut views {
        let has_read = rest(race, view.kart).is_some_and(|rest| rest >= RESULT);
        let (sight, from) = match shot.filter(|_| has_read) {
            Some(shot) => (Sight::Film(shot.kart), shot.view),
            None => (Sight::Own, Chase::BEHIND),
        };
        if sight == Sight::Own {
            shared = Picture::Split;
        }
        if view.sight != sight {
            view.sight = sight;
        }
        let shown = view.shown();
        if !chase.is(from, shown)
            && let Some(kart) = race.kart(shown)
        {
            *chase = Chase::from(from, shown, kart.body());
        }
    }
    picture.set_if_neq(shared);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use sim::Player;

    use super::*;
    use crate::choice::Steps;
    use crate::choice::tests::offer_of;
    use crate::race::{self, Inputs};

    /// A race of this station against bots, which also drive for its players.
    fn station(players: usize, karts: isize) -> World {
        let mut table = Table::new(&offer_of(1, Steps::OnlyChoices)).unwrap();
        table.bring(vec![Player::default(); players]);
        table.refresh();
        table.resize(karts - 10);
        table.start();
        table.refresh();
        let driving = Driving::live(table.race().unwrap(), false).unwrap();
        let mut world = World::new();
        for (rank, (kart, state)) in driving.race().karts().take(players).enumerate() {
            let view = View {
                kart,
                sight: Sight::Own,
                rank,
            };
            world.spawn((view, Chase::behind(kart, state.body())));
        }
        world.insert_resource(table);
        world.insert_resource(driving);
        world.init_resource::<Inputs>();
        world.init_resource::<Picture>();
        world.insert_resource(Time::<Fixed>::from_hz(120.0));
        world.init_resource::<Messages<race::Happened>>();
        world.run_system_once(open).unwrap();
        world
    }

    fn tick(world: &mut World) {
        let asked = bots::complete(world.resource::<Driving>().race(), &[]);
        world.resource_mut::<Inputs>().0 = asked.into_iter().map(Some).collect();
        world.run_system_once(race::advance).unwrap();
        world.run_system_once(film).unwrap();
        world.run_system_once(turn).unwrap();
    }

    /// By rank.
    fn sights(world: &mut World) -> Vec<(KartId, Sight)> {
        let mut views = world.query::<&View>();
        let mut views: Vec<_> = views.iter(world).collect();
        views.sort_by_key(|view| view.rank);
        views.iter().map(|view| (view.kart, view.sight)).collect()
    }

    #[test]
    fn each_view_shows_its_result_then_the_others_until_one_picture_is_left() {
        let mut world = station(2, 4);
        let (mut split, mut whole) = (false, false);
        while !whole {
            tick(&mut world);
            let views = sights(&mut world);
            let race = world.resource::<Driving>().race();
            let is_shared = *world.resource::<Picture>() == Picture::Whole;
            let mut films = 0;
            for (kart, sight) in views {
                let rest = rest(race, kart);
                match sight {
                    Sight::Own => assert!(rest.is_none_or(|rest| rest < RESULT), "{rest:?}"),
                    Sight::Film(filmed) => {
                        films += 1;
                        assert!(rest.unwrap() >= RESULT);
                        let is_late = super::rest(race, filmed).is_some_and(|rest| rest > 5.0);
                        assert!(!is_late || is_shared, "a player still races");
                    }
                }
            }
            split |= films == 1;
            assert_eq!(is_shared, films == 2);
            whole = is_shared;
            assert!(race.clock() < 400.0, "nobody finishes");
        }
        assert!(split, "one of them finishes first");
        world.run_system_once(close).unwrap();
        assert_eq!(*world.resource::<Picture>(), Picture::Split);
        assert!(!world.contains_resource::<Coverage>());
    }
}
