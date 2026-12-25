#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use input::{DriveInput, Pedal};
use proptest::prelude::*;
use session::{MAX_STATIONS, Racing, Refusal, Session, Stage, StationId};
use sim::GridSize;
use track::{GRID_PLACES, Track};

fn session() -> Session {
    let house = include_str!("../../../tracks/house.toml");
    Session::new(Arc::new(Track::parse(house).unwrap()))
}

fn grid(karts: usize) -> GridSize {
    GridSize::new(karts).unwrap()
}

/// Steps with the first `racers` karts following the road, and the others standing still.
fn advance(racing: &mut Racing, racers: usize) {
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

#[test]
fn the_host_chooses_the_grid_and_players_always_have_a_place() {
    let mut session = session();
    let [host, other] = [2, 3].map(|players| {
        let station = session.join().unwrap();
        session.bring(station, players);
        station
    });
    assert_eq!(session.grid(), GridSize::FULL);
    assert_eq!(session.resize(other, grid(7)), Err(Refusal::NotHost));
    session.resize(host, grid(7)).unwrap();
    assert_eq!(session.grid(), grid(7));
    session.resize(host, grid(3)).unwrap();
    assert_eq!(session.grid(), grid(5));
    session.start(host).unwrap();
    session.resize(host, grid(10)).unwrap();
    let race = |session: &mut Session| session.racing_mut().unwrap().race().grid();
    assert_eq!(race(&mut session), grid(5), "from the next race on");
}

#[test]
fn nobody_waits_for_the_bots() {
    let mut session = session();
    let host = session.join().unwrap();
    session.bring(host, 2);
    session.resize(host, grid(3)).unwrap();
    session.start(host).unwrap();
    let racing = session.racing_mut().unwrap();
    while !racing.is_over() {
        advance(racing, 2);
        assert!(racing.race().clock() < 300.0);
    }
    let finished: Vec<_> = racing.race().karts().map(|(_, k)| k.finished()).collect();
    assert!(finished[0].is_some() && finished[1].is_some());
    assert!(finished[2].is_none());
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
        advance(racing, 1);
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
    Resize(usize, usize),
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
        (station.clone(), 1..=GRID_PLACES).prop_map(|(s, n)| Action::Resize(s, n)),
        station.clone().prop_map(Action::Start),
        station.prop_map(Action::BackToLobby),
    ]
}

proptest! {
    /// Whatever happens, the first karts belong to one station each, in order, and the others to
    /// bots.
    #[test]
    fn no_kart_has_two_stations(actions in prop::collection::vec(action(), 0..60)) {
        let mut session = session();
        let mut known: Vec<StationId> = Vec::new();
        for action in actions {
            let at = |index: usize| known.get(index).copied();
            match action {
                Action::Join => known.extend(session.join()),
                Action::Lose(s) => at(s).into_iter().for_each(|s| session.lose(s)),
                Action::ComeBack(s) => { at(s).map(|s| session.come_back(s)); }
                Action::Bring(s, n) => at(s).into_iter().for_each(|s| session.bring(s, n)),
                Action::Resize(s, n) => { at(s).map(|s| session.resize(s, grid(n))); }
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
                prop_assert!(karts.iter().copied().eq(0..karts.len()));
                prop_assert!((1..=racing.race().grid().get()).contains(&karts.len()));
            }
        }
    }
}
