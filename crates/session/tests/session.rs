#![allow(clippy::unwrap_used)]

mod common;

use common::{COURSES, advance, crew, cups, grid, hosted, session};
use proptest::prelude::*;
use session::{
    DRAW, Lots, MAX_STATIONS, NextPlayers, Refusal, Road, Session, Stage, StationId, Terms,
};
use sim::{Governance, GridSize, Items, Player, Stance, Wish};
use track::GRID_PLACES;

#[test]
fn the_host_chooses_the_grid_and_players_always_have_a_place() {
    let mut session = hosted();
    let [host, other] = [2, 3].map(|players| {
        let station = session.join().unwrap();
        session.bring(station, crew(players)).unwrap();
        station
    });
    assert_eq!(session.grid(), GridSize::FULL);
    assert_eq!(session.resize(other, grid(7)), Err(Refusal::NotHost));
    session.resize(host, grid(7)).unwrap();
    assert_eq!(session.grid(), grid(7));
    session.resize(host, grid(3)).unwrap();
    assert_eq!(session.grid(), grid(5));
    session.start(host, NextPlayers::Rotate).unwrap();
    session.resize(host, grid(10)).unwrap();
    let race = |session: &mut Session| session.racing_mut().unwrap().race().grid();
    assert_eq!(race(&mut session), grid(5), "from the next race on");
}

#[test]
fn the_host_chooses_where_the_next_race_is() {
    let cups = cups();
    let mut session = hosted();
    let [host, other] = [1, 1].map(|players| {
        let station = session.join().unwrap();
        session.bring(station, crew(players)).unwrap();
        station
    });
    let refused = session.move_to(other, &cups[1]);
    assert_eq!(refused, Err(Refusal::NotHost));
    let raced = |session: &mut Session| {
        session.start(host, NextPlayers::Rotate).unwrap();
        common::raced(session.racing_mut().unwrap()).unwrap()
    };
    assert_eq!(raced(&mut session), cups[0]);
    session.back_to_lobby(host).unwrap();
    session.move_to(host, &cups[1]).unwrap();
    assert_eq!(raced(&mut session), cups[1]);
}

#[test]
fn the_host_races_on_a_track_without_a_cup() {
    let mut session = session();
    let [host, other] = [2, 1].map(|players| {
        let station = session.join().unwrap();
        session.bring(station, crew(players)).unwrap();
        station
    });
    let source = include_str!("../../../tracks/house.toml").replace("theme = \"", "theme = \"own ");
    let road = Road::read(&source).unwrap();
    let refused = session.start_on(other, road.clone());
    assert_eq!(refused, Err(Refusal::NotHost));
    session.start_on(host, road.clone()).unwrap();
    let racing = session.racing_mut().unwrap();
    assert_eq!(racing.road().source(), source);
    assert_eq!(racing.race().track().theme(), "own house");
    assert_eq!(session.course().cup(), &cups()[0], "the next race stays");
    assert_eq!(session.start_on(host, road), Err(Refusal::Racing));
}

#[test]
fn nobody_waits_for_the_bots() {
    let mut session = hosted();
    let host = session.join().unwrap();
    session.bring(host, crew(2)).unwrap();
    session.resize(host, grid(3)).unwrap();
    session.start(host, NextPlayers::Rotate).unwrap();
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
    let mut session = hosted();
    let host = session.join().unwrap();
    assert_eq!(
        session.start(host, NextPlayers::Rotate),
        Err(Refusal::NoPlayer)
    );
    assert!(matches!(session.stage(), Stage::Lobby));
    session.bring(host, crew(1)).unwrap();
    session.start(host, NextPlayers::Rotate).unwrap();
    assert!(matches!(session.stage(), Stage::Race(_)));
}

#[test]
fn a_room_holds_ten_stations() {
    let mut session = hosted();
    let all: Vec<_> = (0..MAX_STATIONS).map(|_| session.join().unwrap()).collect();
    assert_eq!(session.join(), Err(Refusal::Full));
    session.lose(all[3]);
    assert!(session.join().is_ok_and(|new| !all.contains(&new)));
}

#[test]
fn a_station_that_is_away_keeps_its_karts_until_the_race_ends() {
    let mut session = hosted();
    let [host, away, idle] = [1, 2, 0].map(|players| {
        let station = session.join().unwrap();
        session.bring(station, crew(players)).unwrap();
        station
    });
    session.start(host, NextPlayers::Rotate).unwrap();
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
fn only_the_host_puts_the_items_away() {
    let mut session = hosted();
    let host = session.join().unwrap();
    let guest = session.join().unwrap();
    assert_eq!(session.host(), Some(host));
    assert_eq!(session.items(), Items::Out);
    assert!(session.deal(guest, Items::PutAway).is_err());
    assert_eq!(session.items(), Items::Out);
    session.deal(host, Items::PutAway).unwrap();
    assert_eq!(session.items(), Items::PutAway);
    assert_eq!(session.terms().items, Items::PutAway);
}

#[test]
fn a_moved_room_waits_for_its_stations_and_keeps_its_host() {
    let terms = Terms {
        cup: cups()[1].clone(),
        grid: grid(3),
        governance: Governance::Host,
        items: Items::PutAway,
    };
    let (mut session, expected) = Session::moved(&COURSES, Lots::new(1), &terms, 2).unwrap();
    assert_eq!(session.terms(), terms);
    assert!(session.is_empty());
    let (first, second) = (expected[0], expected[1]);
    assert!(session.come_back(second));
    assert_eq!(session.host(), Some(second));
    let stranger = session.join().unwrap();
    assert!(session.come_back(first));
    assert_eq!(session.host(), Some(first));
    assert_eq!(session.grid().get(), 3);
    assert!(![first, second].contains(&stranger));
    session.lose(first);
    assert_eq!(session.host(), Some(second));
}

#[test]
fn a_station_lost_in_the_lobby_leaves_the_others() {
    let mut session = hosted();
    let [first, second] = [(); 2].map(|()| session.join().unwrap());
    session.bring(second, crew(1)).unwrap();
    session.lose(first);
    assert!(!session.has(first));
    assert_eq!(session.host(), Some(second));
    session.start(second, NextPlayers::Rotate).unwrap();
    session.lose(second);
    assert!(session.is_empty());
    assert!(matches!(session.stage(), Stage::Lobby), "nobody watches");
}

#[test]
fn a_race_is_over_a_while_after_the_first_finish() {
    let mut session = hosted();
    let host = session.join().unwrap();
    session.bring(host, crew(2)).unwrap();
    session.start(host, NextPlayers::Rotate).unwrap();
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
    session.start(host, NextPlayers::Rotate).unwrap();
    assert!(!session.racing_mut().unwrap().is_over());
}

#[derive(Clone, Copy, Debug)]
enum Said {
    Nothing,
    Ready,
    Vote(usize),
}

impl Said {
    fn by(self, players: usize) -> Vec<Player> {
        let stance = match self {
            Self::Nothing => Stance::Preparing,
            Self::Ready => Stance::Ready,
            Self::Vote(cup) => Stance::Voted(cups()[cup].clone()),
        };
        let player = Player {
            stance,
            ..Player::default()
        };
        vec![player; players]
    }
}

#[derive(Clone, Copy, Debug)]
enum Action {
    Join,
    JoinQueue,
    Lose(usize),
    ComeBack(usize),
    Dismiss(usize),
    Bring(usize, usize, Said),
    Govern(usize, Governance),
    LeaveRace(usize),
    Wait(u32),
    Resize(usize, usize),
    OpenQueue(usize),
    CloseQueue(usize),
    OpenPlaces(usize, usize),
    Start(usize, NextPlayers),
    BackToLobby(usize),
}

fn action() -> impl Strategy<Value = Action> {
    let station = || 0..12_usize;
    let next = prop_oneof![Just(NextPlayers::Rotate), Just(NextPlayers::Keep)];
    let said = prop_oneof![
        Just(Said::Nothing),
        Just(Said::Ready),
        (0..2_usize).prop_map(Said::Vote)
    ];
    let governance = prop_oneof![Just(Governance::Together), Just(Governance::Host)];
    prop_oneof![
        2 => Just(Action::Join),
        4 => Just(Action::JoinQueue),
        1 => station().prop_map(Action::Lose),
        1 => station().prop_map(Action::ComeBack),
        1 => station().prop_map(Action::Dismiss),
        3 => (station(), 0..15_usize, said).prop_map(|(s, n, said)| Action::Bring(s, n, said)),
        1 => (0..3_usize, governance).prop_map(|(s, g)| Action::Govern(s, g)),
        1 => station().prop_map(Action::LeaveRace),
        2 => prop_oneof![1..DRAW, Just(DRAW + 1)].prop_map(Action::Wait),
        1 => (station(), 1..=GRID_PLACES).prop_map(|(s, n)| Action::Resize(s, n)),
        1 => (0..3_usize).prop_map(Action::OpenQueue),
        1 => (0..3_usize).prop_map(Action::CloseQueue),
        1 => (0..3_usize, 1..=GRID_PLACES).prop_map(|(s, n)| Action::OpenPlaces(s, n)),
        3 => (0..3_usize, next).prop_map(|(s, n)| Action::Start(s, n)),
        1 => (0..3_usize).prop_map(Action::BackToLobby),
    ]
}

proptest! {
    /// Whatever happens, the first karts belong to one station each, in order, and the others to
    /// bots.
    #[test]
    fn no_kart_has_two_stations(actions in prop::collection::vec(action(), 0..60)) {
        let mut session = hosted();
        let mut known: Vec<StationId> = Vec::new();
        let mut friends: Vec<StationId> = Vec::new();
        let mut places = GRID_PLACES;
        for action in actions {
            let at = |index: usize| known.get(index).copied();
            match action {
                Action::Join => if let Ok(station) = session.join() {
                    known.push(station);
                    friends.push(station);
                },
                Action::JoinQueue => known.extend(session.join_queue()),
                Action::Lose(s) => at(s).into_iter().for_each(|s| session.lose(s)),
                Action::ComeBack(s) => { at(s).map(|s| session.come_back(s)); }
                Action::Dismiss(s) => at(s).into_iter().for_each(|s| session.dismiss(s)),
                Action::Bring(s, n, said) => {
                    at(s).into_iter().for_each(|s| session.bring(s, said.by(n)).unwrap());
                }
                Action::Govern(s, governance) => { at(s).map(|s| session.govern(s, governance)); }
                Action::LeaveRace(s) => at(s).into_iter().for_each(|s| session.leave_race(s)),
                Action::Wait(ticks) => for _ in 0..ticks {
                    let forecast = session.next_line_up(NextPlayers::Rotate);
                    if session.count_down() {
                        prop_assert!(forecast.iter().any(|(_, karts)| !karts.is_empty()));
                        let Stage::Race(racing) = session.stage() else {
                            panic!("a race starts");
                        };
                        for (station, karts) in forecast {
                            prop_assert_eq!(racing.karts_of(station), karts);
                        }
                    }
                },
                Action::Resize(s, n) => { at(s).map(|s| session.resize(s, grid(n))); }
                Action::OpenQueue(s) => { at(s).map(|s| session.open_queue(s)); }
                Action::CloseQueue(s) => { at(s).map(|s| session.close_queue(s)); }
                Action::OpenPlaces(s, n) => {
                    if at(s).is_some_and(|s| session.open_places(s, grid(n)).is_ok()) {
                        places = n;
                    }
                }
                Action::Start(s, next) => {
                    let forecast = session.next_line_up(next);
                    if at(s).is_some_and(|s| session.start(s, next).is_ok()) {
                        prop_assert!(session.line_up().eq(forecast.iter().cloned()));
                        let has_viewer = forecast.iter().any(|(s, _)| !friends.contains(s));
                        let players = forecast.last().map_or(0, |(_, karts)| karts.end);
                        prop_assert!(!has_viewer || players <= places);
                    }
                }
                Action::BackToLobby(s) => { at(s).map(|s| session.back_to_lobby(s)); }
            }
            let mut next = 0;
            for (_, karts) in session.line_up() {
                prop_assert_eq!(karts.start, next);
                next = karts.end;
            }
            prop_assert!(next <= GRID_PLACES);
            prop_assert!(session.waiting().all(|w| session.line_up().all(|(s, _)| s != w)));
            let friend_here = session.line_up().any(|(s, _)| friends.contains(&s));
            prop_assert_eq!(session.host().is_some(), friend_here);
            prop_assert!(session.host().is_none_or(|host| friends.contains(&host)));
            if let Stage::Race(racing) = session.stage() {
                prop_assert!(!session.is_empty());
                let mut karts: Vec<_> = known.iter().flat_map(|s| racing.karts_of(*s)).collect();
                karts.sort_unstable();
                prop_assert!(karts.windows(2).all(|two| two[0] < two[1]));
                prop_assert!(karts.last().is_some_and(|last| *last < racing.race().grid().get()));
            }
        }
    }
}

#[test]
fn players_race_with_what_they_chose() {
    use sim::Driver::{Chef, Wizard};
    use sim::Vehicle::{Racer, Soapbox, Tractor};
    let nothing = Wish::default();
    let kart = |vehicle| Wish {
        vehicle: Some(vehicle),
        ..nothing
    };
    let driven = |vehicle, driver| Wish {
        driver: Some(driver),
        ..kart(vehicle)
    };
    let brought = |crew: Vec<Wish>| {
        let players = crew.into_iter();
        let players = players.map(|wish| Player {
            wish,
            ..Player::default()
        });
        players.collect::<Vec<_>>()
    };
    let mut session = hosted();
    let crews = [
        vec![driven(Racer, Wizard), kart(Tractor)],
        vec![],
        vec![nothing],
    ];
    let [host, idle, other] = crews.map(|crew| {
        let station = session.join().unwrap();
        session.bring(station, brought(crew)).unwrap();
        station
    });
    session.resize(host, grid(4)).unwrap();
    session.start(host, NextPlayers::Rotate).unwrap();
    let racing = session.racing_mut().unwrap();
    assert_eq!(
        racing.race().entrants().entrants(),
        [
            driven(Racer, Wizard).at(0),
            kart(Tractor).at(1),
            nothing.at(2),
            sim::Entrant::of_place(3)
        ]
    );

    while !racing.is_over() {
        advance(racing, 3);
    }
    session.bring(host, brought(vec![kart(Soapbox)])).unwrap();
    session.lose(idle);
    session
        .bring(other, brought(vec![driven(Tractor, Chef)]))
        .unwrap();
    session.start(host, NextPlayers::Rotate).unwrap();
    let race = session.racing_mut().unwrap().race();
    let expected = [kart(Soapbox).at(0), driven(Tractor, Chef).at(1)];
    assert_eq!(race.entrants().entrants()[..2], expected);
}

#[test]
fn each_race_draws_who_starts_where() {
    let orders = |seed| {
        let mut session = Session::moved(&COURSES, Lots::new(seed), &hosted().terms(), 0)
            .unwrap()
            .0;
        let host = session.join().unwrap();
        session.bring(host, crew(2)).unwrap();
        session.resize(host, grid(6)).unwrap();
        let races = (0..50).map(|_| {
            session.start(host, NextPlayers::Rotate).unwrap();
            let racing = session.racing_mut().unwrap();
            assert_eq!(racing.karts_of(host), 0..2);
            let places = racing.race().entrants().places().to_vec();
            session.back_to_lobby(host).unwrap();
            places
        });
        races.collect::<Vec<_>>()
    };
    let races = orders(1);
    assert_eq!(races, orders(1));
    assert_ne!(races, orders(2));
    assert!(races.windows(2).any(|two| two[0] != two[1]));
    for kart in 0..6 {
        for place in 0..6 {
            assert!(races.iter().any(|places| places[kart] == place));
        }
    }
}

#[test]
fn a_track_is_found_by_the_file_that_it_was_read_from() {
    for cup in cups() {
        let course = COURSES.find(&cup).unwrap();
        let found = COURSES.read_from(course.road().source()).unwrap();
        assert!(std::sync::Arc::ptr_eq(found.track(), course.road().track()));
    }
    assert!(COURSES.read_from("another file").is_none());
}
