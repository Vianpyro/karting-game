#![allow(clippy::unwrap_used)]

use protocol::room::{RoomView, StageView};
use sim::{GridSize, Readiness};

#[test]
fn a_crew_is_the_players_of_a_station() {
    let cup = serde_json::from_str("\"house\"").unwrap();
    let view = RoomView {
        stations: vec![
            vec![Readiness::Ready; 3],
            vec![],
            vec![Readiness::Preparing],
        ],
        you: 0,
        host: 0,
        grid: GridSize::new(4).unwrap(),
        cup,
        stage: StageView::Lobby,
        countdown: None,
    };
    assert_eq!(view.crews().collect::<Vec<_>>(), [3, 0, 1]);
}
