#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use input::{DriveInput, Pedal};
use proptest::prelude::*;
use session::{MAX_STATIONS, Refusal, Session, Stage, StationId};
use track::{GRID_PLACES, Track};

fn session() -> Session {
    let house = include_str!("../../../tracks/house.toml");
    Session::new(Arc::new(Track::parse(house).unwrap()))
}

#[test]
fn a_race_needs_a_player() {
    let mut session = session();
    let host = session.join().unwrap();
    assert_eq!(session.start(host), Err(Refusal::NoPlayer));
    assert!(matches!(session.stage(), Stage::Lobby));
    session.bring(host, 1);
    session.start(host).unwrap();
    assert!(matches!(session.stage(), Stage::Race(_)));
}

#[test]
fn a_room_holds_ten_stations() {
    let mut session = session();
    let all: Vec<_> = (0..MAX_STATIONS).map(|_| session.join().unwrap()).collect();
    assert_eq!(session.join(), Err(Refusal::Full));
    session.lose(all[3]);
    assert!(session.join().is_ok_and(|new| !all.contains(&new)));
}

#[test]
fn a_station_that_is_away_keeps_its_karts_until_the_race_ends() {
    let mut session = session();
    let [host, away, idle] = [1, 2, 0].map(|players| {
        let station = session.join().unwrap();
        session.bring(station, players);
        station
    });
    session.start(host).unwrap();
    session.lose(idle);
    assert!(!session.has(idle), "it had nothing to come back to");
    session.lose(away);
    assert!(session.has(away));
    assert_eq!(session.line_up().count(), 1);
    assert!(session.come_back(away));
    assert_eq!(session.line_up().count(), 2);
    assert!(!session.come_back(idle));

    session.lose(away);
    assert_eq!(session.back_to_lobby(away), Err(Refusal::NotHost));
    session.back_to_lobby(host).unwrap();
    assert!(matches!(session.stage(), Stage::Lobby));
    assert!(!session.has(away));
}

#[test]
fn a_station_lost_in_the_lobby_leaves_the_others() {
    let mut session = session();
    let [first, second] = [(); 2].map(|()| session.join().unwrap());
    session.bring(second, 1);
    session.lose(first);
    assert!(!session.has(first));
    assert_eq!(session.host(), Some(second));
    session.start(second).unwrap();
    session.lose(second);
    assert!(session.is_empty());
    assert!(matches!(session.stage(), Stage::Lobby), "nobody watches");
}

#[test]
fn a_race_is_over_a_while_after_the_first_finish() {
    let mut session = session();
    let host = session.join().unwrap();
    session.bring(host, 2);
    session.start(host).unwrap();
    let racing = session.racing_mut().unwrap();
    let mut finished = None;
    while !racing.is_over() {
        let race = racing.race();
        let kart = race.karts().next().unwrap().1;
        let aim = race.track().at(kart.progress().distance + 9.0).position;
        let (to, facing) = (aim - kart.body().position, kart.body().facing());
        let turn = (facing.x * to.z - facing.z * to.x).atan2(facing.dot(to));
        let leader = DriveInput {
            steer: input::Steer::new(turn * 3.0),
            pedal: Pedal::Accelerate,
            ..DriveInput::default()
        };
        racing.step(|kart| match kart.index() {
            0 => leader,
            _ => DriveInput::default(),
        });
        let race = racing.race();
        finished = finished.or(race.karts().next().unwrap().1.finished());
        assert!(race.clock() < 300.0);
    }
    let wait = racing.race().tick().since(finished.unwrap());
    assert_eq!(wait, 45 * 120);
    session.start(host).unwrap();
    assert!(!session.racing_mut().unwrap().is_over());
}

#[derive(Clone, Copy, Debug)]
enum Action {
    Join,
    Lose(usize),
    ComeBack(usize),
    Bring(usize, usize),
    Start(usize),
    BackToLobby(usize),
}

fn action() -> impl Strategy<Value = Action> {
    let station = 0..12_usize;
    prop_oneof![
        Just(Action::Join),
        station.clone().prop_map(Action::Lose),
        station.clone().prop_map(Action::ComeBack),
        (station.clone(), 0..15_usize).prop_map(|(s, n)| Action::Bring(s, n)),
        station.clone().prop_map(Action::Start),
        station.prop_map(Action::BackToLobby),
    ]
}

proptest! {
    /// Whatever happens, karts belong to one station, in order, and the grid is exactly theirs.
    #[test]
    fn every_kart_has_one_station(actions in prop::collection::vec(action(), 0..60)) {
        let mut session = session();
        let mut known: Vec<StationId> = Vec::new();
        for action in actions {
            let at = |index: usize| known.get(index).copied();
            match action {
                Action::Join => known.extend(session.join()),
                Action::Lose(s) => at(s).into_iter().for_each(|s| session.lose(s)),
                Action::ComeBack(s) => { at(s).map(|s| session.come_back(s)); }
                Action::Bring(s, n) => at(s).into_iter().for_each(|s| session.bring(s, n)),
                Action::Start(s) => { at(s).map(|s| session.start(s)); }
                Action::BackToLobby(s) => { at(s).map(|s| session.back_to_lobby(s)); }
            }
            let mut next = 0;
            for (_, karts) in session.line_up() {
                prop_assert_eq!(karts.start, next);
                next = karts.end;
            }
            prop_assert!(next <= GRID_PLACES);
            prop_assert_eq!(session.host().is_none(), session.is_empty());
            if let Stage::Race(racing) = session.stage() {
                prop_assert!(!session.is_empty());
                let mut karts: Vec<_> = known.iter().flat_map(|s| racing.karts_of(*s)).collect();
                karts.sort_unstable();
                let grid: Vec<_> = (0..racing.race().grid().get()).collect();
                prop_assert_eq!(karts, grid);
            }
        }
    }
}
