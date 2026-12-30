#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use authority::{Courses, Lots, Room};
use input::{DriveInput, Pedal, Throw};
use protocol::pairing::StationKey;
use protocol::race::{Inputs, RaceId};
use protocol::room::{RaceView, Reach, StageView, StationMessage::*, Wait};
use session::{Refusal, StationId};
use sim::{Governance, GridSize, Player, Race, Stance, Tick, Tuning};
use track::{Catalog, CupId, Drafts, Track};

const HOUSE: &str = include_str!("../../../tracks/house.toml");

fn catalog() -> Catalog {
    Catalog::of_the_game(Drafts::Left).unwrap()
}

fn courses() -> Courses {
    Courses::of(&catalog()).unwrap()
}

/// The second cup, and its track file.
fn second() -> (CupId, String) {
    let catalog = catalog();
    let cup = catalog.cups().nth(1).unwrap();
    (cup.id.clone(), cup.first().source.clone())
}

fn key(index: u8) -> StationKey {
    StationKey::new([index; 16])
}

fn crew(players: u8) -> Vec<Player> {
    vec![Player::default(); players.into()]
}

fn room(players: &[u8]) -> (Room, Vec<StationId>) {
    let mut room = Room::new(&courses(), Lots::new(1));
    let ids = (0..).zip(players).map(|(i, count)| {
        let id = room.enter(key(i)).unwrap();
        room.receive(id, Players(crew(*count))).unwrap();
        id
    });
    let ids: Vec<_> = ids.collect();
    room.receive(ids[0], Grid(grid(1))).unwrap();
    room.receive(ids[0], Govern(Governance::Host)).unwrap();
    (room, ids)
}

/// Where the room is.
fn start(room: &mut Room, by: StationId) -> Result<(), Refusal> {
    let cup = room.next().cup().clone();
    room.receive(by, Start(cup))
}

fn grid(karts: usize) -> GridSize {
    GridSize::new(karts).unwrap()
}

fn race(room: &Room, station: StationId) -> RaceView {
    match room.view(station).unwrap().stage {
        StageView::Race(race) => race,
        StageView::Lobby => panic!("the race is on"),
    }
}

fn go() -> DriveInput {
    DriveInput {
        pedal: Pedal::Accelerate,
        item: Some(Throw::Forward),
        ..DriveInput::default()
    }
}

fn inputs(first: u32, rows: usize, players: usize) -> Inputs {
    Inputs {
        race: RaceId(1),
        first: Tick::new(first),
        rows: vec![vec![Some(go()).into(); players]; rows],
    }
}

fn applied(room: &mut Room, station: StationId) -> Vec<Option<DriveInput>> {
    room.tick();
    let state = room.state(station).unwrap();
    state.inputs.into_iter().map(Into::into).collect()
}

#[test]
fn the_lobby_shows_each_station_its_place() {
    let (room, ids) = room(&[2, 9, 1]);
    let view = room.view(ids[1]).unwrap();
    assert!(view.crews().eq([2, 8, 0]), "ten players at most");
    assert_eq!((view.you, view.host), (1, 0));
    assert_eq!(view.stage, StageView::Lobby);
    assert!(room.state(ids[0]).is_none());
}

#[test]
fn a_station_comes_back_to_its_karts() {
    let (mut room, ids) = room(&[1, 2]);
    start(&mut room, ids[0]).unwrap();
    room.lose(ids[1]);
    assert!(room.view(ids[0]).unwrap().crews().eq([1, 0]));
    let late = room.enter(key(9)).unwrap();
    assert_eq!(race(&room, late).karts, 0);
    assert!(room.state(late).is_some(), "it can watch");
    room.lose(late);
    assert!(
        room.view(ids[0]).unwrap().crews().eq([1, 0, 0]),
        "away until the race ends"
    );
    assert_eq!(room.enter(key(1)).unwrap(), ids[1]);
    let race = race(&room, ids[1]);
    assert_eq!((race.first, race.karts, race.grid.size()), (1, 2, grid(3)));
}

#[test]
fn a_station_lost_in_the_lobby_is_listed_away_and_the_room_empties() {
    let (mut room, ids) = room(&[1, 2]);
    room.lose(ids[0]);
    let view = room.view(ids[1]).unwrap();
    assert_eq!((view.stations[0].reach, view.host), (Reach::Away, 1));
    room.lose(ids[1]);
    assert!(room.is_empty());
}

#[test]
fn inputs_wait_for_their_tick() {
    let (mut room, ids) = room(&[1, 1]);
    start(&mut room, ids[0]).unwrap();
    room.drive(ids[1], &inputs(1, 2, 1));
    let changed = Inputs {
        rows: vec![vec![Some(DriveInput::default()).into()]; 2],
        ..inputs(1, 2, 1)
    };
    room.drive(ids[1], &changed);
    assert_eq!(applied(&mut room, ids[0]), [None, None]);
    assert_eq!(room.state(ids[1]).unwrap().awaited, Tick::new(3));
    assert_eq!(room.state(ids[0]).unwrap().awaited, Tick::new(0));
    for _ in 0..2 {
        assert_eq!(applied(&mut room, ids[0]), [None, Some(go())]);
    }
    let held = Some(DriveInput { item: None, ..go() });
    for _ in 0..59 {
        assert_eq!(applied(&mut room, ids[0]), [None, held]);
    }
    assert_eq!(applied(&mut room, ids[0]), [None, None]);
}

#[test]
fn inputs_that_make_no_sense_are_ignored() {
    let (mut room, ids) = room(&[1, 1]);
    room.drive(ids[0], &inputs(0, 1, 1));
    start(&mut room, ids[0]).unwrap();
    let other_race = Inputs {
        race: RaceId(2),
        ..inputs(0, 1, 1)
    };
    for wrong in [
        other_race,
        inputs(0, 1, 2),
        inputs(0, 1, 0),
        inputs(60, 1, 1),
    ] {
        room.drive(ids[0], &wrong);
        assert_eq!(room.state(ids[0]).unwrap().awaited, Tick::new(0));
    }
    room.drive(ids[0], &inputs(0, 1000, 1));
    assert_eq!(room.state(ids[0]).unwrap().awaited, Tick::new(60));
    room.drive(ids[0], &inputs(u32::MAX, 3, 1));
    assert_eq!(room.state(ids[0]).unwrap().awaited, Tick::new(60));
}

#[test]
fn late_inputs_tell_the_station_that_it_is_late() {
    let (mut room, ids) = room(&[1]);
    start(&mut room, ids[0]).unwrap();
    (0..10).for_each(|_| room.tick());
    room.drive(ids[0], &inputs(4, 2, 1));
    assert_eq!(room.state(ids[0]).unwrap().awaited, Tick::new(6));
    assert_eq!(applied(&mut room, ids[0]), [None]);
}

#[test]
fn only_the_host_decides() {
    let (mut room, ids) = room(&[0, 1]);
    assert_eq!(start(&mut room, ids[1]), Err(Refusal::NotHost));
    start(&mut room, ids[0]).unwrap();
    assert_eq!(start(&mut room, ids[0]), Err(Refusal::Racing));
    assert_eq!(room.receive(ids[1], BackToLobby), Err(Refusal::NotHost));
    room.receive(ids[0], BackToLobby).unwrap();
    assert_eq!(room.view(ids[1]).unwrap().stage, StageView::Lobby);
    start(&mut room, ids[0]).unwrap();
    assert_eq!(race(&room, ids[1]).id, RaceId(2));
    assert_eq!(room.race(), RaceId(2));
}

#[test]
fn bots_fill_the_grid_and_replace_silent_players() {
    let (mut room, ids) = room(&[1, 1]);
    assert_eq!(room.receive(ids[1], Grid(grid(5))), Err(Refusal::NotHost));
    room.receive(ids[0], Grid(grid(5))).unwrap();
    assert_eq!(room.view(ids[1]).unwrap().grid, grid(5));
    start(&mut room, ids[0]).unwrap();
    assert_eq!(race(&room, ids[1]).grid.size(), grid(5));

    for tick in 0..6 * 120 {
        room.drive(
            ids[0],
            &Inputs {
                rows: vec![vec![Some(DriveInput::default()).into()]],
                ..inputs(tick, 1, 1)
            },
        );
        room.tick();
    }
    let state = room.state(ids[0]).unwrap();
    let track = Arc::new(Track::parse(HOUSE).unwrap());
    let mut seen = Race::new(track, grid(5), Tuning::default(), sim::Items::Out);
    seen.restore(&state.snapshot).unwrap();
    let speeds: Vec<_> = seen.karts().map(|(_, k)| k.body().speed()).collect();
    // Those that start behind the player push it a little before they go round.
    let moving = speeds.iter().filter(|speed| **speed > 5.0).count();
    assert!(speeds[1] > 15.0 && moving >= 4, "{speeds:?}");
    let grid = race(&room, ids[0]).grid;
    let starts = grid
        .places()
        .iter()
        .map(|place| seen.track().grid()[*place].position);
    let karts = seen.karts().map(|(_, k)| k.body().position);
    let distances: Vec<_> = karts
        .zip(starts)
        .map(|(k, start)| k.distance(start))
        .collect();
    assert!(
        distances[0] < distances[1] / 2.0,
        "a player is obeyed: {distances:?}"
    );
}

#[test]
fn a_room_goes_on_elsewhere_with_its_host_its_grid_and_its_cup() {
    let (mut old, ids) = room(&[1, 2]);
    old.receive(ids[0], Grid(grid(5))).unwrap();
    let (cup, source) = second();
    old.receive(ids[0], Cup(cup.clone())).unwrap();
    let keys: Vec<_> = old.stations().collect();
    assert_eq!(keys, [key(0), key(1)]);

    let mut new = Room::moved(&courses(), Lots::new(1), &old.terms(), &keys).unwrap();
    assert!(new.is_in_lobby());
    let second = new.enter(key(1)).unwrap();
    let first = new.enter(key(0)).unwrap();
    let view = new.view(second).unwrap();
    assert_eq!((view.host, view.you, view.grid.get()), (0, 1, 5));
    assert_eq!(view.governance, Governance::Host);
    new.receive(first, Players(crew(1))).unwrap();
    start(&mut new, first).unwrap();
    assert_eq!(view.cup, cup);
    assert_eq!(race(&new, first).track, source);
    assert!(!new.is_in_lobby());
}

#[test]
fn a_race_is_on_until_its_last_player_finishes() {
    let (mut room, ids) = room(&[1]);
    assert!(!room.is_racing());
    start(&mut room, ids[0]).unwrap();
    assert!(room.is_racing());
    room.receive(ids[0], BackToLobby).unwrap();
    assert!(!room.is_racing());
}

#[test]
fn a_lost_station_stays_listed_away_until_the_next_race() {
    let (mut room, ids) = room(&[1, 2]);
    room.lose(ids[1]);
    let view = room.view(ids[0]).unwrap();
    let away = &view.stations[1];
    assert_eq!((away.reach, away.players.len()), (Reach::Away, 2));
    assert!(view.crews().eq([1, 0]));
    assert_eq!(view.you, 0);
    assert_eq!(room.enter(key(1)), Ok(ids[1]), "it comes back to its place");
    let view = room.view(ids[0]).unwrap();
    assert!(view.crews().eq([1, 2]));
}

#[test]
fn a_station_that_leaves_is_forgotten_at_once() {
    let (mut room, ids) = room(&[1, 2]);
    room.leave(ids[1]);
    assert!(room.view(ids[0]).unwrap().crews().eq([1]));
}

#[test]
fn a_race_that_nobody_started_is_a_race_like_any_other() {
    let ready = Player {
        stance: Stance::Ready,
        ..Player::default()
    };
    let (mut room, ids) = room(&[1, 1]);
    room.receive(ids[0], Govern(Governance::Together)).unwrap();
    let (cup, source) = second();
    let vote = Player {
        stance: Stance::Voted(cup.clone()),
        ..Player::default()
    };
    room.receive(ids[1], Players(vec![vote.clone()])).unwrap();
    room.tick();
    let view = room.view(ids[0]).unwrap();
    assert_eq!(view.wait, Wait::Hurrying(30));
    assert!(
        view.stations
            .iter()
            .map(|s| s.players.clone())
            .eq([vec![Player::default()], vec![vote]])
    );

    room.receive(ids[0], Players(vec![ready])).unwrap();
    let mut told = Vec::new();
    while room.is_in_lobby() {
        room.tick();
        told.push(room.wait());
    }
    assert_eq!(told.pop(), Some(Wait::Gathering));
    assert_eq!(told.len(), 3 * 120);
    told.dedup();
    let drawn = [3, 2, 1].map(|seconds| Wait::Drawing {
        seconds,
        vote: Some(1),
    });
    assert_eq!(told, drawn);
    assert_eq!(*room.next().cup(), cup);
    let race = race(&room, ids[1]);
    assert_eq!((race.id, race.first, race.track), (RaceId(1), 1, source));
    assert_eq!(room.state(ids[0]).unwrap().snapshot.tick(), Tick::new(0));
    assert_eq!(applied(&mut room, ids[0]).len(), 2);

    room.close_race();
    assert!(room.is_in_lobby());
}

#[test]
fn the_host_chooses_where_the_next_race_is() {
    let (mut room, ids) = room(&[1, 1]);
    let (cup, source) = second();
    assert_eq!(
        room.receive(ids[1], Cup(cup.clone())),
        Err(Refusal::NotHost)
    );
    let elsewhere = r#"[[cups]]
id = "elsewhere"
name = { en = "", fr = "" }
tracks = [{ id = "a", name = { en = "", fr = "" } }]"#;
    let elsewhere = Catalog::parse(elsewhere, &[("a", HOUSE)], Drafts::Left).unwrap();
    let unknown = Cup(elsewhere.first().id.clone());
    assert_eq!(room.receive(ids[0], unknown), Err(Refusal::UnknownCup));

    start(&mut room, ids[0]).unwrap();
    room.receive(ids[0], Cup(cup.clone())).unwrap();
    assert_eq!(room.view(ids[1]).unwrap().cup, cup);
    assert_eq!(race(&room, ids[1]).track, HOUSE, "the race goes on");
    room.receive(ids[0], BackToLobby).unwrap();
    start(&mut room, ids[0]).unwrap();
    assert_eq!(race(&room, ids[1]).track, source);
}

#[test]
fn a_race_goes_on_without_a_station_that_left() {
    let (mut room, ids) = room(&[1, 1]);
    start(&mut room, ids[0]).unwrap();
    room.receive(ids[1], Leave).unwrap();
    let left = race(&room, ids[1]);
    assert_eq!((left.id, left.karts), (RaceId(1), 0));
    room.drive(ids[1], &inputs(0, 1, 1));
    assert_eq!(room.state(ids[1]).unwrap().awaited, Tick::new(0));
    assert!(room.is_racing());
    room.receive(ids[0], Leave).unwrap();
    assert!(room.is_in_lobby());
    assert_eq!(room.stations().count(), 2);
}
