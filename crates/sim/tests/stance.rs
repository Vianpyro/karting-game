#![allow(clippy::unwrap_used)]

use sim::Readiness;
use sim::Stance::{Preparing, Ready, Voted};
use track::{Catalog, Drafts};

#[test]
fn whoever_votes_is_ready_and_can_take_it_back() {
    let cup = Catalog::of_the_game(Drafts::Left)
        .unwrap()
        .first()
        .id
        .clone();
    let voted = Voted(cup.clone());
    let seen =
        [&Preparing, &Ready, &voted].map(|said| (said.readiness(), said.other(), said.vote()));
    assert_eq!(
        seen,
        [
            (Readiness::Preparing, Ready, None),
            (Readiness::Ready, Preparing, None),
            (Readiness::Ready, Preparing, Some(&cup)),
        ]
    );
}
