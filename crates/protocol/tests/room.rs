#![allow(clippy::unwrap_used)]

use protocol::room::{Reach, RoomView, StageView, StationView, Wait};
use sim::{Governance, GridSize, Items, Player};

fn station(players: usize, reach: Reach) -> StationView {
    StationView {
        players: vec![Player::default(); players],
        reach,
    }
}

#[test]
fn a_crew_is_the_players_of_a_station_that_is_here() {
    let cup = serde_json::from_str("\"house\"").unwrap();
    let view = RoomView {
        stations: vec![
            station(3, Reach::Here),
            station(2, Reach::Away),
            station(0, Reach::Here),
            station(1, Reach::Here),
        ],
        you: 0,
        host: 0,
        grid: GridSize::new(4).unwrap(),
        cup,
        stage: StageView::Lobby,
        governance: Governance::Together,
        items: Items::Out,
        wait: Wait::Gathering,
    };
    assert_eq!(view.crews().collect::<Vec<_>>(), [3, 0, 0, 1]);
    assert_eq!(view.present().count(), 3);
    assert_eq!(Wait::Gathering.seconds(), None);
    assert_eq!(Wait::Hurrying(7).seconds(), Some(7));
    let drawn = Wait::Drawing {
        seconds: 3,
        vote: None,
    };
    assert_eq!(drawn.seconds(), Some(3));
}
