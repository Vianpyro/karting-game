#![allow(clippy::unwrap_used)]

use std::sync::LazyLock;

use input::{DriveInput, Pedal};
use session::{Courses, Lots, Racing, Session, Terms};
use sim::{Governance, GridSize, Player};
use track::{Catalog, CupId, Drafts};

pub(crate) static COURSES: LazyLock<Courses> =
    LazyLock::new(|| Courses::of(&Catalog::of_the_game(Drafts::Left).unwrap()).unwrap());

/// The players decide together.
#[allow(dead_code)]
pub(crate) fn session() -> Session {
    Session::new(&COURSES, Lots::new(1))
}

/// The host decides.
pub(crate) fn hosted() -> Session {
    let terms = Terms {
        governance: Governance::Host,
        ..session().terms()
    };
    Session::moved(&COURSES, Lots::new(1), &terms, 0).unwrap().0
}

#[allow(dead_code)]
pub(crate) fn cups() -> Vec<CupId> {
    let catalog = Catalog::of_the_game(Drafts::Left).unwrap();
    catalog.cups().map(|cup| cup.id.clone()).collect()
}

/// The cup whose track is raced.
#[allow(dead_code)]
pub(crate) fn raced(racing: &Racing) -> Option<CupId> {
    let source = |cup: &CupId| COURSES.find(cup).unwrap().road().source();
    let mut cups = cups().into_iter();
    cups.find(|cup| source(cup) == racing.road().source())
}

pub(crate) fn crew(players: usize) -> Vec<Player> {
    vec![Player::default(); players]
}

pub(crate) fn grid(karts: usize) -> GridSize {
    GridSize::new(karts).unwrap()
}

/// Steps with the first `racers` karts following the road, and the others standing still.
pub(crate) fn advance(racing: &mut Racing, racers: usize) {
    let race = racing.race();
    let inputs: Vec<_> = race
        .karts()
        .take(racers)
        .map(|(_, kart)| {
            let aim = race.track().at(kart.progress().distance + 9.0).position;
            let (to, facing) = (aim - kart.body().position, kart.body().facing());
            let turn = (facing.x * to.z - facing.z * to.x).atan2(facing.dot(to));
            DriveInput {
                steer: input::Steer::new(turn * 3.0),
                pedal: Pedal::Accelerate,
                ..DriveInput::default()
            }
        })
        .collect();
    racing.step(|kart| inputs.get(kart.index()).copied().unwrap_or_default());
}
