#![allow(clippy::unwrap_used)]

use protocol::room::{RoomView, StageView, Wait};
use sim::{Governance, GridSize, Items, Player};

#[test]
fn a_crew_is_the_players_of_a_station() {
    let cup = serde_json::from_str("\"house\"").unwrap();
    let view = RoomView {
        stations: vec![vec![Player::default(); 3], vec![], vec![Player::default()]],
        you: 0,
        host: 0,
        grid: GridSize::new(4).unwrap(),
        cup,
        stage: StageView::Lobby,
        governance: Governance::Together,
        items: Items::Out,
        wait: Wait::Gathering,
    };
    assert_eq!(view.crews().collect::<Vec<_>>(), [3, 0, 1]);
    assert_eq!(Wait::Gathering.seconds(), None);
    assert_eq!(Wait::Hurrying(7).seconds(), Some(7));
    let drawn = Wait::Drawing {
        seconds: 3,
        vote: None,
    };
    assert_eq!(drawn.seconds(), Some(3));
}
