//! Shows the race of the others, through automatic cameras, to whoever has finished theirs.

use authority::over_since;
use bevy::prelude::*;
use director::Broadcast;
use input::Button;
use sim::{KartId, Race, Tick};
use sound::Space;

use crate::Screen;
use crate::players::LocalPlayers;
use crate::race::{Advance, Driving, End, Follow, Inputs, ReadInputs, Show};
use crate::table::{self, Table};
use crate::views::{Arrange, Chase, Sight, View};

/// Where a race that is seen again is seen from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Eye {
    Broadcast,
    Behind(KartId),
}

/// Seconds for which a player reads their result first.
const RESULT: f32 = 3.0;

pub fn plugin(app: &mut App) {
    app.init_resource::<Picture>()
        .add_systems(
            OnEnter(Screen::Race),
            open.in_set(Show).run_if(resource_exists::<Table>),
        )
        .add_systems(OnExit(Screen::Race), close.in_set(End))
        .add_systems(
            FixedUpdate,
            (
                say_ready.after(ReadInputs).before(Advance),
                film.after(Advance),
            )
                .run_if(resource_exists::<Driving>.and_then(resource_exists::<Coverage>)),
        )
        .add_systems(
            Update,
            (
                turn.before(Arrange),
                go_back.before(Follow).run_if(resource_exists::<Table>),
            )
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
pub(crate) struct Coverage {
    /// The karts that somebody drives, here or on another station.
    players: Vec<KartId>,
    space: Space,
    /// From the moment somebody here finishes.
    broadcast: Option<Broadcast>,
    eye: Eye,
}

impl Coverage {
    /// From the automatic cameras to the kart of each player, then back.
    pub(crate) fn change_eye(&mut self) {
        let next = match self.eye {
            Eye::Broadcast => self.players.first(),
            Eye::Behind(kart) => {
                let mut players = self.players.iter();
                players.by_ref().find(|other| **other == kart);
                players.next()
            }
        };
        self.eye = next.map_or(Eye::Broadcast, |kart| Eye::Behind(*kart));
    }

    /// When the race ended for everyone who plays, if it did.
    pub(crate) fn over_since(&self, race: &Race) -> Option<Tick> {
        over_since(race, self.players.iter().copied())
    }

    /// The race goes on from somewhere else.
    pub(crate) fn start_again(&mut self) {
        self.broadcast = None;
    }
}

fn open(mut commands: Commands, driving: Res<Driving>, table: Res<Table>) {
    let race = driving.race();
    let players = match driving.playback() {
        Some(playback) => playback.tape().players(),
        None => 0..table.view().map_or(0, table::players),
    };
    let karts = race.grid().karts();
    commands.insert_resource(Coverage {
        players: karts.skip(players.start).take(players.len()).collect(),
        space: Space::new(shapes::solids(race.track())),
        broadcast: None,
        eye: Eye::Broadcast,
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
        eye,
    } = &mut *coverage;
    let is_film = driving.playback().is_some() && *eye == Eye::Broadcast;
    if is_film || here.any(|kart| rest(race, kart).is_some()) {
        let broadcast = broadcast.get_or_insert_with(|| Broadcast::new(race));
        let accelerating = |kart: &KartId| {
            let asked = driving.asked(*kart).unwrap_or_default();
            (*kart, asked.driving)
        };
        let players: Vec<_> = players.iter().map(accelerating).collect();
        broadcast.follow(race, &players, |from, to| space.is_clear(from, to));
    } else {
        *broadcast = None;
    }
}

/// The drift button, as in the lobby. It does nothing else for a kart that has finished.
fn say_ready(
    driving: Res<Driving>,
    inputs: Res<Inputs>,
    views: Query<&View>,
    mut players: ResMut<LocalPlayers>,
    mut held: Local<Vec<Button>>,
) {
    let now = inputs.0.iter().map(|input| input.unwrap_or_default().drift);
    let before = std::mem::replace(&mut *held, now.collect());
    if driving.playback().is_some() {
        return;
    }
    for view in views.iter().filter(|view| view.sight != Sight::Own) {
        let [was, is] = [&before, &*held].map(|held| held.get(view.rank).copied());
        if (was, is) == (Some(Button::Up), Some(Button::Down)) {
            players.change_mind(view.rank);
        }
    }
}

/// To the menu, which shows the results. A race that is drawn already is told there.
fn go_back(
    driving: Res<Driving>,
    coverage: Res<Coverage>,
    table: Res<Table>,
    mut next: ResMut<NextState<Screen>>,
) {
    let race = driving.race();
    let is_of_the_room = driving.id().is_some() && driving.id() == table.race().map(|race| race.id);
    let Some(over) = coverage.over_since(race).filter(|_| is_of_the_room) else {
        return;
    };
    if table.is_drawn() || race.tick().seconds_since(over) >= RESULT {
        next.set(Screen::Lobby);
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
        let has_read = driving.playback().is_some()
            || rest(race, view.kart).is_some_and(|rest| rest >= RESULT);
        let (sight, from) = match (coverage.eye, shot.filter(|_| has_read)) {
            (Eye::Behind(kart), _) if kart != view.kart => (Sight::Film(kart), Chase::BEHIND),
            (Eye::Broadcast, Some(shot)) => (Sight::Film(shot.kart), shot.view),
            _ => (Sight::Own, Chase::BEHIND),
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
    use input::DriveInput;
    use sim::{Governance, Player, Readiness, Wish};

    use super::*;
    use crate::choice::Steps;
    use crate::choice::tests::offer_of;
    use crate::devices::{Device, Half};
    use crate::race;
    use crate::table::Chance;

    /// A race of this station against bots, which also drive for its players.
    fn station(players: usize, karts: isize) -> World {
        let mut table = Table::new(&offer_of(1, Steps::Skipped), Chance(1)).unwrap();
        table.govern(Governance::Host);
        table.bring(vec![Player::default(); players]);
        table.refresh();
        table.resize(karts - 10);
        table.start();
        table.refresh();
        table.govern(Governance::Together);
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
        world.init_resource::<NextState<Screen>>();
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
            world.run_system_once(go_back).unwrap();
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
                        let is_over = race.karts().all(|(_, kart)| kart.finished().is_some());
                        assert!(!is_late || is_over, "somebody still races");
                    }
                }
            }
            split |= films == 1;
            assert_eq!(is_shared, films == 2);
            whole = is_shared;
            let goes_back = matches!(
                world.resource::<NextState<Screen>>(),
                NextState::Pending(Screen::Lobby)
            );
            assert_eq!(
                goes_back, whole,
                "once the last player has read their result"
            );
            assert!(race.clock() < 400.0, "nobody finishes");
        }
        assert!(split, "one of them finishes first");
        world.run_system_once(close).unwrap();
        assert_eq!(*world.resource::<Picture>(), Picture::Split);
        assert!(!world.contains_resource::<Coverage>());
    }

    #[test]
    fn whoever_has_seen_their_result_says_that_they_are_ready_and_another_race_comes() {
        let mut world = station(1, 2);
        let mut players = LocalPlayers::default();
        players.join(Device::Keyboard(Half::Left), Wish::default());
        world.insert_resource(players);
        let first = world.resource::<Driving>().id();
        let press = |world: &mut World, drift| {
            let asked = bots::complete(world.resource::<Driving>().race(), &[])[0];
            world.resource_mut::<Inputs>().0 = vec![Some(DriveInput { drift, ..asked })];
            world.run_system_cached(say_ready).unwrap();
            let players = world.resource::<LocalPlayers>().players();
            world.resource_mut::<Table>().bring(players);
            world.run_system_once(race::advance).unwrap();
            world.run_system_once(film).unwrap();
            world.run_system_once(turn).unwrap();
            world.resource_mut::<Table>().refresh();
            world.resource::<LocalPlayers>().players()[0]
                .stance
                .readiness()
        };
        while *world.resource::<Picture>() == Picture::Split {
            let drift = match world.resource::<Driving>().tick() % 60 {
                0..30 => Button::Down,
                _ => Button::Up,
            };
            assert_eq!(press(&mut world, drift), Readiness::Preparing);
        }
        press(&mut world, Button::Up);
        for expected in [Readiness::Ready, Readiness::Preparing, Readiness::Ready] {
            assert_eq!(press(&mut world, Button::Down), expected);
            assert_eq!(press(&mut world, Button::Down), expected, "it is held");
            assert_eq!(press(&mut world, Button::Up), expected);
        }
        let mut waited = 0;
        while world.resource::<Table>().race().map(|race| race.id) == first {
            press(&mut world, Button::Up);
            waited += 1;
            assert!(waited < 60 * 120, "no race comes");
        }
        let shown = world.resource::<Driving>().tick();
        press(&mut world, Button::Up);
        assert_eq!(world.resource::<Driving>().tick(), shown, "it waits");
    }
}
