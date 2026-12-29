#![allow(clippy::unwrap_used)]

mod common;

use common::{advance, crew, grid, hosted};
use session::NextPlayers::{Keep, Rotate};
use session::{MAX_VIEWERS, Refusal, Session, Stage, StationId};
use sim::Stance;
use track::GRID_PLACES;

fn friend(session: &mut Session, players: usize) -> StationId {
    let station = session.join().unwrap();
    session.bring(station, crew(players)).unwrap();
    station
}

fn queue(session: &mut Session, viewers: usize) -> Vec<StationId> {
    (0..viewers)
        .map(|_| session.join_queue().unwrap())
        .collect()
}

/// A streamer who plays, with an open queue.
fn stream(places: usize, viewers: usize) -> (Session, StationId, Vec<StationId>) {
    let mut session = hosted();
    let host = friend(&mut session, 1);
    session.open_queue(host).unwrap();
    session.open_places(host, grid(places)).unwrap();
    let viewers = queue(&mut session, viewers);
    (session, host, viewers)
}

fn finish(session: &mut Session) {
    let racing = session.racing_mut().unwrap();
    while !racing.is_over() {
        advance(racing, GRID_PLACES);
        assert!(racing.race().clock() < 300.0);
    }
}

fn racers(session: &Session) -> Vec<StationId> {
    let seats = session.line_up().filter(|(_, karts)| !karts.is_empty());
    seats.map(|(station, _)| station).collect()
}

fn waiting(session: &Session) -> Vec<StationId> {
    session.waiting().collect()
}

#[test]
fn a_room_takes_viewers_once_its_queue_is_open() {
    let mut session = hosted();
    let host = friend(&mut session, 1);
    assert_eq!(session.join_queue(), Err(Refusal::NoQueue));
    assert_eq!(session.close_queue(host), Err(Refusal::NoQueue));
    assert_eq!(session.open_places(host, grid(2)), Err(Refusal::NoQueue));
    session.open_queue(host).unwrap();
    let viewer = session.join_queue().unwrap();
    session.close_queue(host).unwrap();
    assert_eq!(session.join_queue(), Err(Refusal::NoQueue));
    session.start(host, Rotate).unwrap();
    assert_eq!(racers(&session), [host, viewer]);
    session.open_queue(host).unwrap();
    assert!(session.join_queue().is_ok());
}

#[test]
fn only_the_host_opens_the_queue() {
    let mut session = hosted();
    let host = friend(&mut session, 1);
    let other = friend(&mut session, 1);
    assert_eq!(session.open_queue(other), Err(Refusal::NotHost));
    session.open_queue(host).unwrap();
    assert_eq!(session.close_queue(other), Err(Refusal::NotHost));
    assert_eq!(session.open_places(other, grid(2)), Err(Refusal::NotHost));
}

#[test]
fn a_room_holds_a_hundred_viewers() {
    let (mut session, host, viewers) = stream(10, MAX_VIEWERS);
    assert_eq!(viewers.len(), 100);
    assert_eq!(session.join_queue(), Err(Refusal::QueueFull));
    session.start(host, Rotate).unwrap();
    assert_eq!(session.join_queue(), Err(Refusal::QueueFull));
    session.dismiss(viewers[0]);
    assert!(session.join_queue().is_ok());
}

#[test]
fn friends_race_every_time() {
    let mut session = hosted();
    let friends = [(); 2].map(|()| friend(&mut session, 1));
    let host = friends[0];
    session.open_queue(host).unwrap();
    session.open_places(host, grid(8)).unwrap();
    let viewers = queue(&mut session, 20);
    for batch in viewers.chunks(6).take(3) {
        session.start(host, Rotate).unwrap();
        let racers = racers(&session);
        assert_eq!(racers[..2], friends);
        assert_eq!(racers[2..], *batch);
        finish(&mut session);
    }
    session.start(host, Rotate).unwrap();
    let last = [&viewers[18..], &viewers[..4]].concat();
    assert_eq!(racers(&session)[2..], last);
}

#[test]
fn the_same_players_can_race_again() {
    let (mut session, host, viewers) = stream(3, 4);
    session.start(host, Rotate).unwrap();
    finish(&mut session);
    session.start(host, Keep).unwrap();
    assert_eq!(racers(&session)[1..], viewers[..2]);
    finish(&mut session);
    session.start(host, Rotate).unwrap();
    assert_eq!(racers(&session)[1..], viewers[2..]);
    assert_eq!(waiting(&session), viewers[..2]);
}

#[test]
fn the_forecast_is_what_starts() {
    let (mut session, host, _) = stream(5, 6);
    let started = |session: &Session| session.line_up().collect::<Vec<_>>();
    let forecast = session.next_line_up(Rotate);
    session.start(host, Rotate).unwrap();
    assert_eq!(started(&session), forecast);

    let during = session.next_line_up(Rotate);
    assert_ne!(during, forecast);
    finish(&mut session);
    assert_eq!(session.next_line_up(Rotate), during);
    session.back_to_lobby(host).unwrap();
    assert_eq!(session.next_line_up(Rotate), during);
    session.start(host, Rotate).unwrap();
    assert_eq!(started(&session), during);
}

#[test]
fn a_race_stopped_early_counts_for_nobody() {
    let (mut session, host, viewers) = stream(3, 4);
    session.start(host, Rotate).unwrap();
    session.back_to_lobby(host).unwrap();
    session.start(host, Rotate).unwrap();
    assert_eq!(racers(&session)[1..], viewers[..2]);
}

#[test]
fn an_absent_viewer_is_not_called() {
    let (mut session, host, viewers) = stream(2, 3);
    session.lose(viewers[0]);
    assert!(session.has(viewers[0]));
    session.start(host, Rotate).unwrap();
    assert_eq!(racers(&session)[1..], [viewers[1]]);
    finish(&mut session);
    assert!(session.come_back(viewers[0]));
    session.start(host, Rotate).unwrap();
    assert_eq!(racers(&session)[1..], [viewers[0]]);
}

#[test]
fn a_seated_viewer_who_leaves_is_out() {
    let (mut session, host, viewers) = stream(3, 2);
    session.start(host, Rotate).unwrap();
    session.lose(viewers[0]);
    assert!(session.come_back(viewers[0]), "the race is still on");
    session.lose(viewers[0]);
    finish(&mut session);
    session.start(host, Rotate).unwrap();
    assert!(!session.has(viewers[0]));
    assert_eq!(racers(&session)[1..], [viewers[1]]);
}

#[test]
fn a_friend_takes_the_place_of_a_viewer() {
    let mut session = hosted();
    let host = friend(&mut session, 0);
    session.open_queue(host).unwrap();
    let viewers = queue(&mut session, 10);
    session.start(host, Rotate).unwrap();
    assert_eq!(racers(&session), viewers, "the streamer only comments");
    let friend = friend(&mut session, 1);
    finish(&mut session);
    session.start(host, Rotate).unwrap();
    assert_eq!(racers(&session), [&[friend], &viewers[1..]].concat());
    assert_eq!(waiting(&session), viewers[..1]);
}

#[test]
fn friends_can_take_every_place() {
    let (mut session, host, viewers) = stream(2, 1);
    let friend = friend(&mut session, 3);
    session.start(host, Rotate).unwrap();
    assert_eq!(racers(&session), [host, friend]);
    assert_eq!(waiting(&session), viewers);
}

#[test]
fn a_dismissed_viewer_leaves() {
    let (mut session, host, viewers) = stream(3, 4);
    session.start(host, Rotate).unwrap();
    for gone in [viewers[0], viewers[2], host] {
        session.dismiss(gone);
    }
    assert!(!session.has(viewers[0]) && !session.has(viewers[2]));
    assert_eq!(racers(&session), [host, viewers[1]]);
    assert_eq!(waiting(&session), [viewers[3]]);
}

#[test]
fn a_seated_viewer_can_drop_and_return_in_the_lobby() {
    let (mut session, host, viewers) = stream(3, 2);
    session.start(host, Rotate).unwrap();
    session.back_to_lobby(host).unwrap();
    session.lose(viewers[0]);
    session.lose(viewers[1]);
    assert_eq!(racers(&session), [host]);
    assert!(session.come_back(viewers[0]));
    session.start(host, Rotate).unwrap();
    assert_eq!(racers(&session), [host, viewers[0]]);
    assert!(!session.has(viewers[1]));
}

#[test]
fn a_viewer_has_one_place() {
    let (mut session, host, viewers) = stream(6, 1);
    session.bring(viewers[0], crew(4)).unwrap();
    session.start(host, Rotate).unwrap();
    session.bring(viewers[0], crew(4)).unwrap();
    let karts: Vec<_> = session.line_up().map(|(_, karts)| karts).collect();
    assert_eq!(karts, [0..1, 1..2]);
}

#[test]
fn the_grid_has_a_place_for_each_viewer() {
    let (mut session, host, _) = stream(6, 9);
    session.resize(host, grid(2)).unwrap();
    assert_eq!(session.grid(), grid(6));
    session.start(host, Rotate).unwrap();
    assert_eq!(session.racing_mut().unwrap().race().grid(), grid(6));
}

#[test]
fn the_streamer_takes_the_room_back() {
    let (mut session, streamer, viewers) = stream(3, 4);
    let friend = friend(&mut session, 1);
    session.lose(streamer);
    assert_eq!(session.host(), Some(friend));
    session.start(friend, Rotate).unwrap();
    assert_eq!(racers(&session)[1..], viewers[..2]);
    session.close_queue(friend).unwrap();
    assert_eq!(session.open_queue(friend), Err(Refusal::NotHost));
    finish(&mut session);
    session.back_to_lobby(friend).unwrap();
    assert!(session.come_back(streamer));
    assert_eq!(session.host(), Some(streamer));
    assert_eq!(waiting(&session), viewers[2..]);
    session.open_queue(streamer).unwrap();
}

#[test]
fn a_viewer_holds_nobody_up() {
    let (session, _, viewers) = stream(2, 1);
    let players = session.players(viewers[0], &(1..2));
    let stances: Vec<_> = players.iter().map(|player| &player.stance).collect();
    assert_eq!(stances, [&Stance::Ready]);
}

#[test]
fn a_viewer_never_decides() {
    let (mut session, streamer, viewers) = stream(3, 2);
    session.start(streamer, Rotate).unwrap();
    session.lose(streamer);
    assert_eq!(session.host(), None);
    assert!(!session.is_empty());
    finish(&mut session);
    assert_eq!(session.start(viewers[0], Rotate), Err(Refusal::NotHost));
    assert!(session.come_back(streamer));
    session.start(streamer, Rotate).unwrap();
    assert_eq!(racers(&session), [&[streamer], &viewers[..]].concat());
}

#[test]
fn a_streamer_alone_can_drop_and_return() {
    let (mut session, streamer, _) = stream(3, 0);
    session.start(streamer, Rotate).unwrap();
    session.lose(streamer);
    assert!(session.is_empty());
    assert!(matches!(session.stage(), Stage::Lobby));
    assert!(session.come_back(streamer));
    assert_eq!(session.host(), Some(streamer));
    assert!(session.join_queue().is_ok());
}
