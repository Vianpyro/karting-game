#![allow(clippy::unwrap_used)]

mod common;

use std::ops::Range;

use common::{advance, crew, cups, grid, hosted, session};
use session::NextPlayers::Rotate;
use session::{DRAW, PATIENCE, Presence, Refusal, Session, StationId, Wait};
use sim::Stance::{Preparing, Ready, Voted};
use sim::{Governance, Player, Stance, TICKS_PER_SECOND, Vehicle, Wish};

fn say(stances: &[Stance]) -> Vec<Player> {
    let players = stances.iter().map(|stance| Player {
        stance: stance.clone(),
        ..Player::default()
    });
    players.collect()
}

fn vote(cup: usize) -> Stance {
    Voted(cups()[cup].clone())
}

fn stations<const N: usize>(session: &mut Session, crews: [&[Stance]; N]) -> [StationId; N] {
    crews.map(|stances| {
        let station = session.join().unwrap();
        session.bring(station, say(stances)).unwrap();
        station
    })
}

fn stances(session: &Session, station: StationId, places: &Range<usize>) -> Vec<Stance> {
    let players = session.players(station, places).into_iter();
    players.map(|player| player.stance).collect()
}

/// Whether a race starts within these ticks.
fn wait(session: &mut Session, ticks: u32) -> bool {
    (0..ticks).any(|_| session.count_down())
}

fn left(session: &Session) -> Option<u32> {
    match session.wait() {
        Wait::Hurrying(left) => Some(*left),
        Wait::Gathering | Wait::Drawing(_) => None,
    }
}

fn drawn(session: &Session) -> Option<Option<usize>> {
    match session.wait() {
        Wait::Drawing(drawing) => Some(drawing.vote),
        Wait::Gathering | Wait::Hurrying(_) => None,
    }
}

#[test]
fn a_race_is_drawn_once_everyone_is_ready_and_starts_a_while_later() {
    let mut session = session();
    let [first, second, _idle] = stations(&mut session, [&[vote(1), Preparing], &[Preparing], &[]]);
    assert!(!wait(&mut session, 2 * PATIENCE));
    assert!(matches!(session.wait(), Wait::Gathering), "one of three");

    session.bring(first, say(&[vote(1), Ready])).unwrap();
    session.bring(second, say(&[Ready])).unwrap();
    assert!(!wait(&mut session, 1));
    assert_eq!(drawn(&session), Some(Some(0)));
    assert_eq!(*session.course().cup(), cups()[1]);
    assert!(!wait(&mut session, DRAW - 1));
    assert!(wait(&mut session, 1));
    let racing = session.racing_mut().unwrap();
    assert_eq!(*racing.course().cup(), cups()[1]);
    assert_eq!(racing.karts_of(second), 2..3);
    assert!(matches!(session.wait(), Wait::Gathering));
    assert_eq!(stances(&session, first, &(0..2)), [Preparing, Preparing]);
}

#[test]
fn the_draw_lasts_three_seconds_and_the_others_have_thirty() {
    assert_eq!(
        [DRAW, PATIENCE],
        [3, 30].map(|seconds| seconds * TICKS_PER_SECOND)
    );
}

#[test]
fn half_of_the_players_wait_for_the_others_only_so_long() {
    let mut session = session();
    let [first, second] = stations(&mut session, [&[Ready], &[Preparing]]);
    wait(&mut session, 1);
    assert_eq!(left(&session), Some(PATIENCE));
    wait(&mut session, 100);
    assert_eq!(left(&session), Some(PATIENCE - 100));
    session.bring(first, say(&[Preparing])).unwrap();
    wait(&mut session, 1);
    assert_eq!(left(&session), None, "nobody is ready any more");

    session.bring(second, say(&[vote(0)])).unwrap();
    wait(&mut session, 1);
    assert_eq!(left(&session), Some(PATIENCE), "from the start");
    wait(&mut session, PATIENCE - 1);
    assert_eq!(left(&session), Some(1));
    wait(&mut session, 1);
    assert_eq!(drawn(&session), Some(Some(1)));
    assert!(wait(&mut session, DRAW));
    assert_eq!(session.racing_mut().unwrap().karts_of(first), 0..1);
}

#[test]
fn nothing_changes_a_race_that_is_drawn() {
    let mut session = session();
    let [host, other] = stations(&mut session, [&[vote(1)], &[Ready]]);
    wait(&mut session, 1);
    let refused = Err(Refusal::Drawn);
    assert_eq!(session.start(host, Rotate), refused);
    assert_eq!(session.move_to(host, &cups()[0]), refused);
    assert_eq!(session.resize(other, grid(3)), refused);
    assert_eq!(session.govern(host, Governance::Host), refused);

    let racer = Wish {
        vehicle: Some(Vehicle::Racer),
        ..Wish::default()
    };
    let changed = Player {
        wish: racer,
        stance: Preparing,
    };
    session.bring(host, vec![changed; 2]).unwrap();
    assert_eq!(stances(&session, host, &(0..1)), [vote(1)]);
    let [late] = stations(&mut session, [&[Preparing]]);
    let line_up: Vec<_> = session.line_up().collect();
    assert_eq!(line_up, [(host, 0..1), (other, 1..2), (late, 2..2)]);
    session.lose(other);
    assert!(session.has(other), "its kart waits for it");
    assert_eq!(stances(&session, other, &(1..2)), [Ready]);
    session.bring(host, vec![]).unwrap();
    assert_eq!(stances(&session, host, &(0..1)), [Preparing]);
    session.bring(host, say(&[Preparing])).unwrap();

    assert!(wait(&mut session, DRAW));
    let racing = session.racing_mut().unwrap();
    assert_eq!(racing.karts_of(other), 1..2);
    assert_eq!(racing.karts_of(late), 2..2);
    assert_eq!(*racing.course().cup(), cups()[1]);
    assert!(session.come_back(other));
}

#[test]
fn the_players_drawn_have_to_be_there_at_the_start() {
    let mut session = session();
    let [gone, _watching] = stations(&mut session, [&[Ready], &[]]);
    wait(&mut session, 1);
    assert!(drawn(&session).is_some());
    session.lose(gone);
    assert!(!wait(&mut session, 2 * DRAW));
    assert!(matches!(session.wait(), Wait::Gathering));
    assert!(session.racing_mut().is_none());
}

#[test]
fn each_vote_has_the_same_odds_and_each_cup_has_without_a_vote() {
    let mut wins = [0; 3];
    let mut free = vec![0; cups().len()];
    for seed in 0..400 {
        let courses = &common::COURSES;
        let mut session = Session::new(courses, session::Lots::new(seed));
        stations(&mut session, [&[vote(0), vote(1)], &[Ready, vote(1)]]);
        wait(&mut session, 1);
        let number = drawn(&session).unwrap().unwrap();
        let cup = usize::from(number != 0);
        assert_eq!(*session.course().cup(), cups()[cup]);
        wins[[0, 1, 9, 2][number]] += 1;

        let mut session = Session::new(courses, session::Lots::new(seed));
        stations(&mut session, [&[Ready], &[Ready]]);
        wait(&mut session, 1);
        assert_eq!(drawn(&session), Some(None));
        let cup = cups().iter().position(|cup| cup == session.course().cup());
        free[cup.unwrap()] += 1;
    }
    assert!(
        wins.iter().all(|wins| (100..170).contains(wins)),
        "{wins:?}"
    );
    let fair = 400 / cups().len();
    let around = fair * 4 / 5..fair * 6 / 5;
    assert!(free.iter().all(|wins| around.contains(wins)), "{free:?}");
}

#[test]
fn whoever_plays_alone_starts_without_a_vote() {
    let mut session = session();
    let [screen, player] = stations(&mut session, [&[], &[]]);
    assert_eq!(session.start(player, Rotate), Err(Refusal::NotHost));
    assert_eq!(session.start(screen, Rotate), Err(Refusal::NoPlayer));
    session.bring(player, crew(1)).unwrap();
    assert_eq!(session.start(screen, Rotate), Err(Refusal::Together));
    session.move_to(player, &cups()[1]).unwrap();
    session.start(player, Rotate).unwrap();
    assert_eq!(session.start(player, Rotate), Err(Refusal::Racing));
    session.back_to_lobby(player).unwrap();
    session.bring(player, crew(2)).unwrap();
    assert_eq!(session.start(player, Rotate), Err(Refusal::Together));
    assert_eq!(session.back_to_lobby(player), Err(Refusal::Together));
    session.resize(player, grid(4)).unwrap();
    session.resize(screen, grid(3)).unwrap();
    session.lose(player);
    assert_eq!(session.resize(player, grid(5)), Err(Refusal::NotHost));
}

#[test]
fn a_host_who_decides_waits_for_nobody_and_hears_what_the_others_want() {
    let mut session = hosted();
    let [host, other] = stations(&mut session, [&[Ready], &[vote(1)]]);
    assert_eq!(session.governance(), Governance::Host);
    assert!(!wait(&mut session, 2 * PATIENCE));
    assert!(matches!(session.wait(), Wait::Gathering));
    assert_eq!(stances(&session, other, &(1..2)), [vote(1)]);
    assert_eq!(session.resize(other, grid(3)), Err(Refusal::NotHost));
    assert_eq!(session.start(other, Rotate), Err(Refusal::NotHost));
    session.start(host, Rotate).unwrap();
    assert_eq!(*session.racing_mut().unwrap().course().cup(), cups()[0]);
    session.back_to_lobby(host).unwrap();

    let together = Governance::Together;
    assert_eq!(session.govern(other, together), Err(Refusal::NotHost));
    session.govern(host, together).unwrap();
    assert_eq!(session.governance(), together);
    session.bring(host, say(&[Ready])).unwrap();
    session.bring(other, say(&[Preparing])).unwrap();
    wait(&mut session, 1);
    assert_eq!(left(&session), Some(PATIENCE));
    session.govern(host, Governance::Host).unwrap();
    wait(&mut session, 1);
    assert_eq!(left(&session), None);
}

#[test]
fn nobody_waits_for_a_station_that_left_the_race() {
    let mut session = session();
    let [first, second] = stations(&mut session, [&[Ready], &[Ready]]);
    session.leave_race(first);
    session.resize(first, grid(3)).unwrap();
    assert!(wait(&mut session, DRAW + 1));
    session.leave_race(first);
    let racing = session.racing_mut().unwrap();
    assert_eq!(
        (racing.karts_of(first), racing.karts_of(second)),
        (0..0, 1..2)
    );
    while !racing.is_over() {
        let race = racing.race();
        let inputs: Vec<_> = race.karts().map(|_| input::DriveInput::default()).collect();
        assert_eq!(inputs.len(), 3);
        advance(racing, 2);
        assert!(racing.race().clock() < 300.0);
    }
    let second_kart = racing.race().karts().nth(1).unwrap().1;
    assert!(second_kart.finished().is_some());

    session.bring(first, say(&[vote(1)])).unwrap();
    session.bring(second, say(&[Ready])).unwrap();
    assert!(wait(&mut session, DRAW + 1), "both race again");
    assert_eq!(session.racing_mut().unwrap().karts_of(first), 0..1);
    session.leave_race(second);
    assert!(session.racing_mut().is_some());
    session.leave_race(first);
    assert!(session.racing_mut().is_none(), "nobody is left in it");
}

#[test]
fn a_race_that_is_on_ends_before_the_next_draw() {
    let mut session = session();
    let [host] = stations(&mut session, [&[]]);
    session.bring(host, say(&[Ready])).unwrap();
    session.start(host, Rotate).unwrap();
    session.bring(host, say(&[vote(1)])).unwrap();
    assert!(!wait(&mut session, 2 * DRAW));
    assert_eq!(drawn(&session), None);
    let racing = session.racing_mut().unwrap();
    while !racing.is_over() {
        advance(racing, 1);
    }
    assert!(wait(&mut session, DRAW + 1));
    assert_eq!(*session.racing_mut().unwrap().course().cup(), cups()[1]);
}

#[test]
fn whoever_has_no_place_has_no_vote() {
    let mut session = session();
    let ready = [const { Ready }; 10];
    let [_, second] = stations(&mut session, [&ready, &[Preparing]]);
    wait(&mut session, 1);
    assert_eq!(drawn(&session), Some(None));
    assert_eq!(stances(&session, second, &(10..10)), []);
}

#[test]
fn a_vote_is_for_a_cup_of_the_game() {
    let elsewhere = r#"[[cups]]
id = "elsewhere"
name = { en = "", fr = "" }
tracks = [{ id = "a", name = { en = "", fr = "" } }]"#;
    let house = include_str!("../../../tracks/house.toml");
    let elsewhere = track::Catalog::parse(elsewhere, &[("a", house)], track::Drafts::Left);
    let unknown = elsewhere.unwrap().first().id.clone();
    let mut session = session();
    let [player] = stations(&mut session, [&[Preparing]]);
    let vote = say(&[Voted(unknown.clone())]);
    assert_eq!(session.bring(player, vote), Err(Refusal::UnknownCup));
    assert_eq!(stances(&session, player, &(0..1)), [Preparing]);
    assert_eq!(session.move_to(player, &unknown), Err(Refusal::UnknownCup));
}

#[test]
fn whoever_is_lost_is_listed_with_what_they_said_and_races_once_drawn() {
    let mut session = session();
    let said = [Ready, vote(1)];
    let [first, second] = stations(&mut session, [&said, &[Preparing, Preparing]]);
    session.lose(first);
    assert_eq!(
        session.listing(),
        [(first, Presence::Away), (second, Presence::Here)]
    );
    let kept = session.kept_players(first).into_iter();
    assert_eq!(kept.map(|player| player.stance).collect::<Vec<_>>(), said);

    assert!(session.come_back(first));
    session.bring(second, say(&[Ready, Ready])).unwrap();
    session.count_down();
    assert!(drawn(&session).is_some());
    session.lose(first);
    let both = [(first, Presence::Here), (second, Presence::Here)];
    assert_eq!(session.listing(), both, "its karts wait for it");
}
