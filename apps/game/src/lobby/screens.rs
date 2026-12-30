//! Looks at every screen of the menu, in every shape of window.

use std::time::{Duration, Instant};

use bevy::ecs::system::RunSystemOnce;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::input::mouse::MouseButtonInput;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiGlobalTransform;
use bevy::window::PrimaryWindow;
use net::testing::{FakePhone, open_station, start_server};
use protocol::invitation::RoomRequest;
use protocol::pairing::{Ask, Menu, PhoneKey};
use sim::{Driver, Vehicle};
use track::GRID_PLACES;

use super::curtain::Leaf;
use super::front::{Goal, Pick, Way};
use super::hands::{Hand, Hands, Pointer, Target};
use super::people::{Panel, People};
use super::{Answer, Card, Deed, Doubt, Draft, Entrance, Front, Mine, Rack, Then, Tile, plugin};
use crate::cardboard::{EDGE, Sheet, Tiled};
use crate::choice::tests::{offer_named, offer_of};
use crate::choice::{Offer, Steps, read};
use crate::devices::{Device, Half};
use crate::direct::tests::{develop, snap, studio_of};
use crate::menu::Page;
use crate::phones::{self, Phones};
use crate::players::LocalPlayers;
use crate::race::Driving;
use crate::races::tests::{album, stocked};
use crate::settings::{Settings, Theme};
use crate::table::{Chance, Server, Standing, Table};
use crate::texts::Language;
use crate::tracks::tests::{Folder, full};
use crate::versions::Versions;
use crate::{Screen, engine, menu, race};

const LAPTOP: UVec2 = UVec2::new(1280, 800);
/// Where a format has the least room, just before the next one.
const NARROWEST_WIDE: UVec2 = UVec2::new(1200, 800);
const NARROWEST_SQUARE: UVec2 = UVec2::new(960, 800);

fn game(size: UVec2, language: Language, theme: Theme) -> App {
    game_with(the_longest(Steps::OnlyChoices), size, language, theme)
}

/// What players have, on the cup whose name takes the most room.
fn the_longest(steps: Steps) -> Offer {
    let mut offer = read(steps, None).unwrap();
    let names = offer
        .cups()
        .map(|cup| cup.name.fr.len().max(cup.name.en.len()));
    let (at, _) = names.enumerate().max_by_key(|(_, name)| *name).unwrap();
    offer.choose(at);
    offer
}

fn game_with(offer: Offer, size: UVec2, language: Language, theme: Theme) -> App {
    let mut app = studio_of(size, engine::plugins());
    app.init_state::<Screen>()
        .insert_resource(offer)
        .insert_resource(album(7))
        .insert_resource(full(7))
        .insert_resource(Chance(1))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
        .insert_resource(Settings::in_language(language).in_theme(theme))
        .insert_resource(Server("http://127.0.0.1:9".into()))
        .add_plugins((race::plugin, plugin, menu::plugin, phones::plugin));
    app.finish();
    app.cleanup();
    app.update();
    app.update();
    app
}

fn screens() -> [(Front, Hand); 22] {
    let one = |at| Mine::One {
        at,
        deed: Deed::Rename,
    };
    let naming = Mine::Naming {
        at: 0,
        name: "Wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww".into(),
    };
    let deleting = Mine::Deleting {
        at: 1,
        answer: Doubt::Keep,
    };
    let mine = |mine| (Front::Mine(mine), Hand::Keyboard);
    [
        (Front::Tiles(Tile::Tracks), Hand::Keyboard),
        mine(Mine::List(0)),
        mine(Mine::List(6)),
        mine(Mine::Start(0)),
        mine(one(0)),
        mine(one(1)),
        mine(one(6)),
        mine(naming),
        mine(deleting),
        (Front::Tiles(Tile::Play), Hand::Keyboard),
        (Front::Tiles(Tile::Garage), Hand::Keyboard),
        (Front::Tiles(Tile::Races), Hand::Keyboard),
        (Front::Races(0), Hand::Keyboard),
        (Front::Races(6), Hand::Keyboard),
        (Front::Tiles(Tile::Online(Entrance::Join)), Hand::Keyboard),
        (Front::Settings(Page::Game.first()), Hand::Keyboard),
        (Front::Settings(Page::Sound.first()), Hand::Keyboard),
        (Front::Garage(Rack::Vehicles), Hand::Keyboard),
        (Front::Garage(Rack::Drivers), Hand::Keyboard),
        (Front::Code(Draft::default()), Hand::Keyboard),
        (
            Front::Code(Draft::default()),
            Hand::Gamepad(Entity::PLACEHOLDER),
        ),
        (
            Front::Leaving {
                from: Tile::Play,
                answer: Answer::Stay,
            },
            Hand::Keyboard,
        ),
    ]
}

/// The most that the side of the menu has to hold.
fn crowd(app: &mut App, votes: usize) {
    let world = app.world_mut();
    let pads: Vec<_> = (0..8).map(|_| world.spawn_empty().id()).collect();
    let longest = world.resource::<Offer>().cup().id.clone();
    let mut players = world.resource_mut::<LocalPlayers>();
    let halves = [Half::Left, Half::Right].map(Device::Keyboard);
    for device in halves
        .into_iter()
        .chain(pads.into_iter().map(Device::Gamepad))
    {
        players.join(device, sim::Wish::default());
        players.change_driving(device);
    }
    (0..votes).for_each(|player| players.vote(player, &longest));
    let panel = world.query_filtered::<Entity, With<Panel>>().single(world);
    let code = Node {
        width: vmin(25),
        height: vmin(25),
        ..default()
    };
    world.entity_mut(panel.unwrap()).with_child(code);
}

fn show(app: &mut App, front: Front, hand: Hand) {
    *app.world_mut().resource_mut::<Front>() = front;
    app.world_mut().resource_mut::<Hands>().hand = hand;
    app.update();
    app.update();
}

type Written<'w, 's> = Query<
    'w,
    's,
    (
        &'static Text,
        &'static ChildOf,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
>;

/// Each text that can be read, what holds it, and where it is.
fn written(texts: Written) -> Vec<(String, Entity, Rect)> {
    let seen = texts
        .iter()
        .filter(|(text, .., shown)| shown.get() && !text.0.is_empty());
    seen.map(|(text, parent, node, at, _)| {
        let place = Rect::from_center_size(at.translation, node.size());
        // The line of a font is taller than its letters.
        let letters = place.inflate(-0.12 * node.size().y);
        (text.0.clone(), parent.0, letters)
    })
    .collect()
}

fn check_texts(size: UVec2) {
    for language in [Language::French, Language::English] {
        let mut app = game(size, language, Theme::Light);
        crowd(&mut app, GRID_PLACES);
        for (front, hand) in screens() {
            show(&mut app, front.clone(), hand);
            check(&mut app, &format!("{front:?} at {size}, {language:?}"));
        }
        for latest in ["0.0.1", "10.10.10"] {
            app.insert_resource(Versions::told(protocol::versions::Versions {
                server: "10.10.10".parse().ok(),
                room: 0,
                latest: latest.parse().ok(),
            }));
            show(&mut app, Front::Tiles(Tile::Update), Hand::Keyboard);
            check(&mut app, &format!("{latest} at {size}, {language:?}"));
        }
    }
}

type Held<'w, 's> = Query<
    'w,
    's,
    (
        &'static Node,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        Option<&'static Text>,
    ),
    Without<CalculatedClip>,
>;

/// What is outside of the card that holds it.
fn spilt(cards: Query<(Entity, &Sheet)>, children: Query<&Children>, pieces: Held) -> Vec<String> {
    let mut found = Vec::new();
    let cards = cards
        .iter()
        .filter(|(_, sheet)| matches!(sheet, Sheet::Card));
    for (card, _) in cards {
        let (_, held, at, ..) = pieces.get(card).unwrap();
        let back = at.affine().inverse();
        let room = Rect::from_center_size(Vec2::ZERO, held.size()).inflate(1.0);
        let below = children.iter_descendants(card);
        for (node, held, at, shown, text) in below.filter_map(|id| pieces.get(id).ok()) {
            // The marks and the edges are around the cards on purpose.
            if !shown.get() || node.position_type == PositionType::Absolute {
                continue;
            }
            let middle = back.transform_point2(at.translation);
            let place = Rect::from_center_size(middle, held.size());
            if room.union(place) != room {
                let text = text.map(|text| &text.0);
                found.push(format!("{text:?} at {place:?} in {room:?}"));
            }
        }
    }
    found
}

fn check(app: &mut App, on: &str) {
    let spilt = app.world_mut().run_system_once(spilt).unwrap();
    assert!(spilt.is_empty(), "out of their card on {on}: {spilt:#?}");
    let texts = app.world_mut().run_system_once(written).unwrap();
    assert!(texts.len() > 10);
    let size = app.world_mut().query::<&Window>().single(app.world());
    let window = Rect::from_corners(Vec2::ZERO, size.unwrap().physical_size().as_vec2());
    for (n, (text, parent, place)) in texts.iter().enumerate() {
        assert_eq!(window.union(*place), window, "{text:?} is out on {on}");
        for (other, beside, under) in &texts[n + 1..] {
            let is_free = parent == beside || place.intersect(*under).is_empty();
            assert!(is_free, "{other:?} is over {text:?} on {on}");
        }
    }
}

/// The steps of the game, then with every number of cards that changes how they are arranged.
fn check_steps(size: UVec2) {
    let the_game = [Language::French, Language::English];
    let the_game = the_game.map(|language| (the_longest(Steps::All), language));
    let others = [
        (1, Language::French),
        (2, Language::English),
        (4, Language::French),
        (6, Language::French),
        (7, Language::English),
    ];
    let longest = the_longest(Steps::All).cup().name.clone();
    let name = |_| [longest.en.clone(), longest.fr.clone()];
    let others = others.map(|(cups, language)| (offer_named(cups, Steps::All, name), language));
    for (offer, language) in the_game.into_iter().chain(others) {
        let cups = offer.cups().count();
        let mut app = game_with(offer, size, language, Theme::Light);
        crowd(&mut app, GRID_PLACES);
        let last = Card::Cup(cups - 1);
        let steps = [Card::Mode(0), Card::Cup(0), last].map(|card| Front::Choosing {
            card,
            then: Then::Tiles,
        });
        for front in [Front::default()].into_iter().chain(steps) {
            show(&mut app, front.clone(), Hand::Keyboard);
            check(
                &mut app,
                &format!("{front:?} of {cups} at {size}, {language:?}"),
            );
        }
    }
}

#[test]
fn the_cards_of_the_steps_are_apart() {
    check_steps(UVec2::new(1920, 1080));
}

#[test]
fn the_cards_of_the_steps_are_apart_in_an_old_shape() {
    check_steps(UVec2::new(1024, 768));
}

#[test]
fn the_cards_of_the_steps_are_apart_in_a_square_window() {
    check_steps(UVec2::new(1024, 1024));
}

#[test]
fn the_cards_of_the_steps_are_apart_in_a_tall_window() {
    check_steps(UVec2::new(576, 1024));
}

/// The tile of the room, from the server that has it or that refuses.
async fn check_room(size: UVec2) {
    let server = start_server().await;
    for language in [Language::French, Language::English] {
        let mut app = game(size, language, Theme::Light);
        app.insert_resource(Server(server.clone()));
        // A server starts the race once half of the players are ready.
        crowd(&mut app, GRID_PLACES / 2 - 1);
        let unknown = RoomRequest::Join {
            code: "0000-0000".parse().unwrap(),
        };
        for entry in [RoomRequest::Create, unknown] {
            let mut table = app.world_mut().resource_mut::<Table>();
            table.go_home();
            table.go(&Server(server.clone()), entry).unwrap();
            let start = Instant::now();
            while !has_settled(&app) {
                assert!(start.elapsed() < Duration::from_secs(20));
                app.update();
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            let online = Front::Tiles(Tile::Online(Entrance::Create));
            for (front, hand) in [(Front::default(), Hand::Keyboard), (online, Hand::Mouse)] {
                show(&mut app, front, hand);
                let on = format!("{:?} at {size}, {language:?}, {hand:?}", standing(&app));
                check(&mut app, &on);
            }
        }
    }
}

fn has_settled(app: &App) -> bool {
    let table = app.world().resource::<Table>();
    match table.standing() {
        Standing::Home | Standing::Refused(_) => true,
        Standing::Connecting => false,
        Standing::In(_) => table.view().is_some(),
    }
}

fn standing(app: &App) -> Standing {
    app.world().resource::<Table>().standing()
}

#[tokio::test]
async fn the_texts_of_a_room_are_apart() {
    for size in [UVec2::new(1920, 1080), UVec2::new(1024, 768)] {
        check_room(size).await;
    }
}

#[tokio::test]
async fn the_texts_of_a_room_are_apart_in_a_narrow_window() {
    for size in [UVec2::new(1024, 1024), UVec2::new(576, 1024)] {
        check_room(size).await;
    }
}

#[test]
fn texts_are_apart_in_a_wide_window() {
    check_texts(UVec2::new(1920, 1080));
}

#[test]
fn texts_are_apart_in_a_window_of_a_laptop() {
    check_texts(LAPTOP);
}

#[test]
fn texts_are_apart_in_an_old_shape() {
    check_texts(UVec2::new(1024, 768));
}

#[test]
fn texts_are_apart_in_a_square_window() {
    check_texts(UVec2::new(1024, 1024));
}

#[test]
fn texts_are_apart_in_a_tall_window() {
    check_texts(UVec2::new(576, 1024));
}

#[test]
fn texts_are_apart_in_the_narrowest_wide_window() {
    check_texts(NARROWEST_WIDE);
}

#[test]
fn texts_are_apart_in_the_narrowest_old_shape() {
    check_texts(NARROWEST_SQUARE);
}

#[test]
fn the_cards_of_the_steps_are_apart_in_the_narrowest_wide_window() {
    check_steps(NARROWEST_WIDE);
}

#[test]
fn the_cards_of_the_steps_are_apart_in_the_narrowest_old_shape() {
    check_steps(NARROWEST_SQUARE);
}

#[tokio::test]
async fn the_texts_of_a_room_are_apart_in_a_window_of_a_laptop() {
    check_room(LAPTOP).await;
}

#[tokio::test]
async fn the_texts_of_a_room_are_apart_in_the_narrowest_wide_window() {
    check_room(NARROWEST_WIDE).await;
}

#[tokio::test]
async fn the_texts_of_a_room_are_apart_in_the_narrowest_old_shape() {
    check_room(NARROWEST_SQUARE).await;
}

fn press(app: &mut App, key_code: KeyCode) {
    app.world_mut().write_message(KeyboardInput {
        key_code,
        logical_key: Key::Unidentified(NativeKey::Unidentified),
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
}

#[test]
fn the_frame_after_a_press_shows_the_whole_next_screen() {
    use KeyCode::{ArrowRight, Escape, F1, F4, Tab};
    let mut app = game(UVec2::new(640, 360), Language::French, Theme::Light);
    let mut before = develop(&mut app).pixels;
    for key in [ArrowRight, F4, F1, Tab] {
        // The code is left before the settings are opened.
        if key == F1 {
            *app.world_mut().resource_mut::<Front>() = Front::default();
            before = develop(&mut app).pixels;
        }
        press(&mut app, key);
        let first = snap(&mut app);
        assert_ne!(first, before, "{key:?} does nothing");
        before = develop(&mut app).pixels;
        assert!(first == before, "{key:?} takes more than a frame");
    }
    press(&mut app, Escape);
    app.update();
    press(&mut app, Escape);
    let first = snap(&mut app);
    assert!(first == develop(&mut app).pixels);
}

#[test]
fn a_race_of_the_disk_is_seen_from_its_page_and_back() {
    let (_folder, races) = stocked("menu");
    let mut app = game(UVec2::new(640, 360), Language::French, Theme::Light);
    app.insert_resource(races);
    let screen = |app: &App| *app.world().resource::<State<Screen>>().get();
    let go = |app: &mut App, to| {
        app.world_mut().resource_mut::<NextState<Screen>>().set(to);
        app.update();
    };
    // The menu lists them as it opens.
    go(&mut app, Screen::Race);
    go(&mut app, Screen::Lobby);
    show(&mut app, Front::Races(0), Hand::Keyboard);
    let read = |app: &mut App| {
        let texts = app.world_mut().run_system_once(written).unwrap();
        texts.into_iter().map(|(text, ..)| text).collect::<Vec<_>>()
    };
    assert!(read(&mut app).contains(&"Garder".into()));
    press(&mut app, KeyCode::Tab);
    app.update();
    app.update();
    assert!(read(&mut app).contains(&"Gardée".into()));

    press(&mut app, KeyCode::Enter);
    app.update();
    app.update();
    assert_eq!(screen(&app), Screen::Race);
    assert!(app.world().resource::<Driving>().playback().is_some());
    go(&mut app, Screen::Lobby);
    assert_eq!(*app.world().resource::<Front>(), Front::Races(0));
    app.update();
    assert_eq!(screen(&app), Screen::Lobby, "it is seen once");
}

#[test]
fn a_player_makes_a_track_names_it_races_on_it_and_deletes_it() {
    let (_folder, tracks) = Folder::new("made");
    let mut app = game(UVec2::new(640, 360), Language::French, Theme::Light);
    app.insert_resource(tracks.clone());
    let strike = |app: &mut App, key| {
        press(app, key);
        app.update();
    };
    let front = |app: &App| app.world().resource::<Front>().clone();
    let one = |at, deed| Front::Mine(Mine::One { at, deed });
    show(&mut app, Front::Tiles(Tile::Tracks), Hand::Keyboard);
    strike(&mut app, KeyCode::Enter);
    assert_eq!(front(&app), Front::Mine(Mine::List(0)));
    strike(&mut app, KeyCode::Enter);
    assert_eq!(front(&app), Front::Mine(Mine::Start(0)));
    strike(&mut app, KeyCode::Enter);
    assert_eq!(front(&app), one(0, Deed::Race));
    let names = || {
        let all = tracks.all().unwrap();
        all.iter()
            .map(|own| own.name.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(), ["Ma piste"]);

    strike(&mut app, KeyCode::ArrowRight);
    strike(&mut app, KeyCode::Enter);
    let write = |app: &mut App, key_code, logical_key| {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    };
    write(&mut app, KeyCode::Space, Key::Space);
    write(&mut app, KeyCode::KeyA, Key::Character("à".into()));
    write(&mut app, KeyCode::KeyA, Key::Character("à".into()));
    write(&mut app, KeyCode::Backspace, Key::Backspace);
    write(&mut app, KeyCode::Enter, Key::Enter);
    assert_eq!(front(&app), one(0, Deed::Race));
    assert_eq!(names(), ["Ma piste à"]);

    let start = Instant::now();
    while app.world().resource::<Table>().race().is_none() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "it is never read"
        );
        strike(&mut app, KeyCode::Enter);
    }
    while *app.world().resource::<State<Screen>>().get() != Screen::Race {
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "it never starts"
        );
        app.update();
    }
    let raced = app.world().resource::<Driving>().source().to_owned();
    assert_eq!(raced, tracks.all().unwrap()[0].source);
    app.world_mut()
        .resource_mut::<NextState<Screen>>()
        .set(Screen::Lobby);
    app.update();
    app.update();
    assert_eq!(front(&app), one(0, Deed::Race), "back to its page");

    let delete = Front::Mine(Mine::Deleting {
        at: 0,
        answer: Doubt::Keep,
    });
    show(&mut app, delete, Hand::Keyboard);
    strike(&mut app, KeyCode::Enter);
    assert_eq!((front(&app), names().len()), (one(0, Deed::Delete), 1));
    strike(&mut app, KeyCode::Enter);
    strike(&mut app, KeyCode::ArrowRight);
    strike(&mut app, KeyCode::Enter);
    assert_eq!(
        (front(&app), names().len()),
        (Front::Mine(Mine::List(0)), 0)
    );
}

#[test]
fn a_letter_held_with_f3_is_only_for_the_debug_mode() {
    let mut app = game(UVec2::new(640, 360), Language::French, Theme::Light);
    let mut tap = |code, key: Key, state| {
        app.world_mut().write_message(KeyboardInput {
            key_code: code,
            logical_key: key,
            state,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        app.world().resource::<Front>().clone()
    };
    use ButtonState::{Pressed, Released};
    let letter = |text: &str| Key::Character(text.into());
    let online = Front::Tiles(Tile::Online(Entrance::Create));
    assert_eq!(tap(KeyCode::F3, Key::F3, Pressed), Front::default());
    assert_eq!(tap(KeyCode::KeyD, letter("d"), Pressed), Front::default());
    tap(KeyCode::KeyD, letter("d"), Released);
    assert_eq!(tap(KeyCode::F3, Key::F3, Released), Front::default());
    assert_eq!(tap(KeyCode::KeyD, letter("d"), Pressed), online);
}

fn aimed(targets: Query<(&Target, &UiGlobalTransform, &InheritedVisibility)>) -> Vec<(Goal, Vec2)> {
    let seen = targets.iter().filter(|(.., shown)| shown.get());
    seen.map(|(target, at, _)| (target.0, at.translation))
        .collect()
}

fn pointed(pointer: Pointer) -> Option<Goal> {
    pointer.goal()
}

#[test]
fn the_mouse_reaches_whatever_can_be_pressed() {
    let mut app = game(UVec2::new(1280, 704), Language::French, Theme::Light);
    app.world_mut()
        .resource_mut::<LocalPlayers>()
        .join(Device::Keyboard(Half::Left), sim::Wish::default());
    let mut reached = Vec::new();
    for (front, hand) in screens() {
        show(&mut app, front.clone(), hand);
        for (goal, at) in app.world_mut().run_system_once(aimed).unwrap() {
            let world = app.world_mut();
            let mut window = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
            let mut window = window.single_mut(world).unwrap();
            window.set_physical_cursor_position(Some(at.as_dvec2()));
            let found = world.run_system_once(pointed).unwrap();
            // The buttons of the grid lie on their tile.
            assert_eq!(found, Some(goal), "{front:?}");
            reached.push(goal);
        }
    }
    let rows = Page::ALL.into_iter().flat_map(|page| page.rows()).copied();
    let letters = (0..32).map(Goal::Letter);
    let wanted = [
        Goal::Tile(Tile::Play),
        Goal::Tile(Tile::Online(Entrance::Create)),
        Goal::Tile(Tile::Online(Entrance::Join)),
        Goal::Tile(Tile::Settings),
        Goal::Karts(-1),
        Goal::Karts(1),
        Goal::Change,
        Goal::Portrait(0),
        Goal::Tile(Tile::Garage),
        Goal::Tile(Tile::Races),
        Goal::Race(5),
        Goal::Keep(5),
        Goal::Leaf(Way::Right),
        Goal::Leaf(Way::Left),
        Goal::Rack(Rack::Drivers),
        Goal::Pick(Pick::Vehicle(Vehicle::Tractor)),
        Goal::Pick(Pick::Driver(Driver::Propeller)),
        Goal::Stay,
        Goal::Leave,
        Goal::Back,
    ];
    for goal in wanted.into_iter().chain(rows.map(Goal::Row)).chain(letters) {
        assert!(reached.contains(&goal), "{goal:?}");
    }
}

fn click(app: &mut App, goal: Goal) {
    let world = app.world_mut();
    let found = world.run_system_once(aimed).unwrap().into_iter();
    let (_, at) = { found }.find(|(aimed, _)| *aimed == goal).unwrap();
    let mut window = world.query_filtered::<(Entity, &mut Window), With<PrimaryWindow>>();
    let (id, mut window) = window.single_mut(world).unwrap();
    window.set_physical_cursor_position(Some(at.as_dvec2()));
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window: id,
        });
        app.update();
    }
    app.update();
}

#[test]
fn the_mouse_dresses_the_player_whose_portrait_it_pressed() {
    let mut app = game(UVec2::new(1280, 704), Language::French, Theme::Light);
    let mut players = app.world_mut().resource_mut::<LocalPlayers>();
    for half in [Half::Left, Half::Right] {
        players.join(Device::Keyboard(half), sim::Wish::default());
    }
    app.update();
    app.update();
    let pick = |vehicle| Goal::Pick(Pick::Vehicle(vehicle));
    let vehicles = |app: &App| {
        let players = app.world().resource::<LocalPlayers>().players();
        [0, 1].map(|player: usize| players[player].wish.vehicle)
    };
    click(&mut app, Goal::Portrait(1));
    assert_eq!(
        *app.world().resource::<Front>(),
        Front::Garage(Rack::Vehicles)
    );
    click(&mut app, pick(Vehicle::Tractor));
    assert_eq!(vehicles(&app), [None, Some(Vehicle::Tractor)]);
    press(&mut app, KeyCode::Escape);
    app.update();
    app.update();
    click(&mut app, Goal::Tile(Tile::Garage));
    click(&mut app, pick(Vehicle::Racer));
    assert_eq!(
        vehicles(&app),
        [Some(Vehicle::Racer), Some(Vehicle::Tractor)]
    );
}

#[tokio::test]
async fn the_pictures_are_about_everyone_in_the_room() {
    let server = Server(start_server().await);
    let mut app = game(LAPTOP, Language::French, Theme::Light);
    let wish = |vehicle| sim::Wish {
        vehicle: Some(vehicle),
        driver: None,
    };
    let party = |app: &mut App| {
        let mine = wish(Vehicle::Soapbox);
        let world = app.world_mut();
        let party = world.run_system_once(move |people: People| people.party(mine));
        let party = party.unwrap();
        let vehicles = party.all.iter();
        let vehicles = vehicles.map(|(place, one)| (*place, one.vehicle));
        (party.own, vehicles.collect::<Vec<_>>())
    };
    assert_eq!(party(&mut app), (0, vec![(0, Vehicle::Soapbox)]));

    let mut host = Table::new(app.world().resource::<Offer>(), Chance(1)).unwrap();
    host.go(&server, RoomRequest::Create).unwrap();
    let start = Instant::now();
    let code = loop {
        assert!(start.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(10)).await;
        if let Standing::In(code) = host.standing() {
            break code;
        }
    };
    host.bring(vec![sim::Player {
        wish: wish(Vehicle::Tractor),
        ..default()
    }]);
    let mut players = app.world_mut().resource_mut::<LocalPlayers>();
    players.join(Device::Keyboard(Half::Left), wish(Vehicle::Racer));
    let mut table = app.world_mut().resource_mut::<Table>();
    table.go(&server, RoomRequest::Join { code }).unwrap();
    let everyone = (1, vec![(0, Vehicle::Tractor), (1, Vehicle::Racer)]);
    while party(&mut app) != everyone {
        assert!(start.elapsed() < Duration::from_secs(20));
        app.update();
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

type Pieces<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static UiGlobalTransform,
        Option<&'static Text>,
        Has<BackgroundGradient>,
    ),
>;

/// Where the texts and the holes below a target are, from its corner, in hundredths of the smaller
/// side of the window. The holes have no name.
fn laid(
    In(from): In<Goal>,
    targets: Query<(Entity, &Target)>,
    (pieces, children): (Pieces, Query<&Children>),
    window: Single<&Window>,
) -> Vec<(String, Rect)> {
    let unit = window.physical_size().min_element() as f32 / 100.0;
    let (card, _) = targets.iter().find(|(_, target)| target.0 == from).unwrap();
    let (node, at, ..) = pieces.get(card).unwrap();
    let (back, corner) = (at.affine().inverse(), 0.5 * node.size());
    let mut found: Vec<(String, Rect)> = Vec::new();
    let below = children.iter_descendants_depth_first(card);
    for (node, at, text, is_hole) in below.filter_map(|id| pieces.get(id).ok()) {
        if text.is_none() && !is_hole {
            continue;
        }
        let middle = back.transform_point2(at.translation) + corner;
        let place = Rect::from_center_size(middle / unit, node.size() / unit);
        let name = text.map(|text| text.0.clone()).unwrap_or_default();
        // The letters of a sticker lie on their own shadow.
        found.pop_if(|(last, _)| !name.is_empty() && *last == name);
        found.push((name, place));
    }
    found
}

fn maps(
    In(from): In<Goal>,
    targets: Query<(Entity, &Target)>,
    children: Query<&Children>,
    images: Query<&ImageNode, Without<Tiled>>,
) -> Vec<AssetId<Image>> {
    let (card, _) = targets.iter().find(|(_, target)| target.0 == from).unwrap();
    let below = children.iter_descendants(card);
    below
        .filter_map(|id| Some(images.get(id).ok()?.image.id()))
        .collect()
}

/// Where what a card holds begins, and how large its holes are.
fn check_card(app: &mut App, card: Card, wanted: &[(&str, [f32; 4])]) {
    let world = app.world_mut();
    let found = world.run_system_once_with(laid, Goal::Card(card)).unwrap();
    let names = |all: Vec<&str>| all.join("|");
    assert_eq!(
        names(found.iter().map(|(name, _)| name.as_str()).collect()),
        names(wanted.iter().map(|(name, _)| *name).collect())
    );
    for ((name, place), (_, wanted)) in found.iter().zip(wanted) {
        let size = if name.is_empty() {
            place.size()
        } else {
            Vec2::ZERO
        };
        let place = [place.min.x, place.min.y, size.x, size.y];
        let is_there = place.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.2);
        assert!(
            is_there,
            "{name:?} of {card:?} is at {place:.2?}, not {wanted:?}"
        );
    }
}

fn choosing(cups: usize, size: UVec2, card: Card) -> App {
    let offer = offer_of(cups, Steps::All);
    let mut app = game_with(offer, size, Language::French, Theme::Light);
    let then = Then::Tiles;
    show(&mut app, Front::Choosing { card, then }, Hand::Keyboard);
    app
}

const WIDE: UVec2 = UVec2::new(1600, 900);
const SQUARE: UVec2 = UVec2::new(1000, 1000);
const TALL: UVec2 = UVec2::new(900, 1600);

#[test]
fn a_cup_shows_its_name_above_its_maps() {
    let mut app = choosing(2, WIDE, Card::Cup(1));
    let above = [
        ("Coupe 1", [2.4, 2.4, 0.0, 0.0]),
        ("1 piste", [19.4, 3.4, 0.0, 0.0]),
        ("En chantier", [30.0, 3.6, 0.0, 0.0]),
        ("", [2.4, 9.1, 58.4, 46.9]),
    ];
    check_card(&mut app, Card::Cup(1), &above);
    let mut app = choosing(4, WIDE, Card::Cup(1));
    let low = [
        ("Coupe 1", [2.4, 2.4, 0.0, 0.0]),
        ("1 piste", [17.7, 3.1, 0.0, 0.0]),
        ("En chantier", [28.3, 3.3, 0.0, 0.0]),
        ("", [2.4, 8.5, 58.4, 15.8]),
    ];
    check_card(&mut app, Card::Cup(1), &low);
}

#[test]
fn a_cup_has_a_hole_for_each_track() {
    let mut app = choosing(6, TALL, Card::Cup(2));
    let tall = [
        ("Coupe 2", [2.4, 2.4, 0.0, 0.0]),
        ("2 pistes", [2.4, 6.4, 0.0, 0.0]),
        ("", [2.4, 11.1, 9.2, 28.5]),
        ("", [12.7, 11.1, 9.2, 28.5]),
    ];
    check_card(&mut app, Card::Cup(2), &tall);
    let maps = app
        .world_mut()
        .run_system_once_with(maps, Goal::Card(Card::Cup(2)));
    let [first, second] = maps.unwrap()[..] else {
        panic!("a map for each track");
    };
    assert_ne!(first, second);
}

fn doors(
    targets: Query<(Entity, &Target)>,
    children: Query<&Children>,
    doors: Query<&UiTransform, With<Leaf>>,
) -> Vec<f32> {
    let (card, _) = targets
        .iter()
        .find(|(_, target)| target.0 == Goal::Card(Card::Cup(2)))
        .unwrap();
    let below = children.iter_descendants(card);
    below
        .filter_map(|id| Some(doors.get(id).ok()?.scale.x))
        .collect()
}

#[test]
fn the_maps_of_a_cup_are_uncovered_in_turn_once_they_are_seen() {
    let mut app = choosing(6, WIDE, Card::Mode(0));
    // The other screens are built one after the other.
    (0..20).for_each(|_| app.update());
    let after = |app: &mut App, millis| {
        let step = Duration::from_millis(millis);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(step));
        app.update();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        app.world_mut().run_system_once(doors).unwrap()
    };
    assert_eq!(after(&mut app, 2000), [1.0, 1.0]);
    let card = Card::Cup(0);
    let then = Then::Tiles;
    show(&mut app, Front::Choosing { card, then }, Hand::Keyboard);
    let halfway = after(&mut app, 300);
    assert!(halfway[0] < halfway[1] && halfway[1] < 1.0, "{halfway:?}");
    assert_eq!(after(&mut app, 350).len(), 1);
    assert!(after(&mut app, 100).is_empty());
}

#[test]
fn the_race_of_the_home_has_room_in_every_shape() {
    for size in [
        LAPTOP,
        NARROWEST_WIDE,
        NARROWEST_SQUARE,
        SQUARE,
        TALL,
        UVec2::new(1190, 1000),
    ] {
        let mut app = game(size, Language::French, Theme::Light);
        crowd(&mut app, GRID_PLACES);
        show(&mut app, Front::default(), Hand::Keyboard);
        let play = Goal::Tile(Tile::Play);
        let found = app.world_mut().run_system_once_with(laid, play).unwrap();
        let (_, hole) = found.iter().find(|(name, _)| name.is_empty()).unwrap();
        assert!(hole.height() > 10.0, "{:.1} at {size}", hole.height());
    }
}

#[test]
fn the_mode_shows_the_start_of_a_track_above_its_name() {
    let mut app = choosing(2, WIDE, Card::Mode(0));
    let wanted = [
        ("", [2.4, 2.4, 73.1, 42.1]),
        ("Grand Prix", [2.4, 46.0, 0.0, 0.0]),
        ("Entre amis", [2.4, 52.6, 0.0, 0.0]),
    ];
    check_card(&mut app, Card::Mode(0), &wanted);
}

/// Where the targets are in the window, in the same unit.
fn aims(
    targets: Query<(
        &Target,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>,
    window: Single<&Window>,
) -> Vec<(Goal, Rect)> {
    let unit = window.physical_size().min_element() as f32 / 100.0;
    let seen = targets.iter().filter(|(.., shown)| shown.get());
    seen.map(|(target, node, at, _)| {
        let place = Rect::from_center_size(at.translation / unit, node.size() / unit);
        (target.0, place)
    })
    .collect()
}

#[test]
fn cards_are_of_one_size_and_equally_far_apart() {
    for (cups, size, columns, wanted) in [
        (1, WIDE, 1, [31.0, 25.0, 108.8, 83.3]),
        (1, SQUARE, 1, [5.0, 25.0, 57.0, 83.3]),
        (1, TALL, 1, [5.0, 25.0, 57.0, 161.1]),
        (4, WIDE, 2, [5.0, 25.0, 68.2, 51.6]),
        (5, WIDE, 3, [5.0, 25.0, 46.0, 51.6]),
        (5, TALL, 2, [5.0, 25.0, 29.3, 66.9]),
    ] {
        let mut app = choosing(cups, size, Card::Cup(0));
        let aims = app.world_mut().run_system_once(aims).unwrap();
        let place = |at| {
            let mut aims = aims.iter();
            aims.find(|(goal, _)| *goal == Goal::Card(Card::Cup(at)))
                .unwrap()
                .1
        };
        let first = place(0);
        let found = [first.min.x, first.min.y, first.max.x, first.max.y];
        let is_there = found.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.2);
        assert!(
            is_there,
            "{found:.2?}, not {wanted:?} with {cups} at {size}"
        );
        for at in 1..cups {
            let from = vec2((at % columns) as f32, (at / columns) as f32);
            // The edge of the cardboard is below a card.
            let step = first.size() + vec2(3.4, 3.4 + EDGE);
            let away = (place(at).center() - first.center() - from * step).abs();
            assert!(
                away.max_element() < 1.0,
                "card {at} of {cups} is {away} away"
            );
            let size = (place(at).size() - first.size()).abs();
            assert!(
                size.max_element() < 0.3,
                "card {at} of {cups} is larger by {size}"
            );
        }
    }
}

#[test]
fn the_arrows_of_the_pages_are_beside_the_title() {
    // The arrow that leads nowhere keeps its place.
    for (card, way, x) in [(0, Way::Right, 40.6), (6, Way::Left, 33.1)] {
        let mut app = choosing(7, WIDE, Card::Cup(card));
        let aims = app.world_mut().run_system_once(aims).unwrap();
        let mut arrows = aims
            .iter()
            .filter(|(goal, _)| matches!(goal, Goal::Leaf(_)));
        let (goal, at) = arrows.next().unwrap();
        assert_eq!(*goal, Goal::Leaf(way));
        assert!((at.min - vec2(x, 16.7)).abs().max_element() < 0.2, "{at:?}");
        assert!(arrows.next().is_none());
    }
}

async fn play(app: &mut App, phone: &mut FakePhone, what: &str, is_done: impl Fn(&App) -> bool) {
    let start = Instant::now();
    while !is_done(app) {
        assert!(start.elapsed() < Duration::from_secs(20), "{what}");
        app.update();
        phone.run(Duration::from_millis(10)).await;
    }
    app.update();
    phone.run(Duration::from_millis(100)).await;
}

#[tokio::test]
async fn a_phone_starts_the_race_of_a_station_that_may() {
    let server = start_server().await;
    let (phones, token) = open_station(&server).await;
    let mut phone = FakePhone::join(&server, token, PhoneKey::new([7; 16])).await;
    phone.open().await;
    let mut app = game(UVec2::new(576, 1024), Language::English, Theme::Light);
    app.insert_resource(Phones(phones));
    let has_player = |app: &App| app.world().resource::<LocalPlayers>().len() == 1;
    play(&mut app, &mut phone, "the phone joins", has_player).await;
    assert_eq!(phone.menus.last(), Some(&Menu::Open));

    let server = Server(server);
    let mut host = Table::new(app.world().resource::<Offer>(), Chance(1)).unwrap();
    host.go(&server, RoomRequest::Create).unwrap();
    let code = loop {
        phone.run(Duration::from_millis(10)).await;
        match host.standing() {
            Standing::In(code) => break code,
            Standing::Connecting => {}
            other => panic!("{other:?}"),
        }
    };
    host.govern(sim::Governance::Host);
    while host
        .view()
        .is_none_or(|view| view.governance != sim::Governance::Host)
    {
        phone.run(Duration::from_millis(10)).await;
        host.refresh();
    }
    let mut table = app.world_mut().resource_mut::<Table>();
    table.go(&server, RoomRequest::Join { code }).unwrap();
    play(&mut app, &mut phone, "the room opens", has_settled).await;
    assert_eq!(phone.menus.last(), Some(&Menu::Guest));

    app.world_mut().resource_mut::<Table>().go_home();
    app.update();
    phone.run(Duration::from_millis(100)).await;
    assert_eq!(phone.menus.last(), Some(&Menu::Open));
    for ask in [Ask::Down, Ask::Down, Ask::Down, Ask::Press, Ask::Right] {
        phone.ask(ask);
    }
    let takes = |app: &App| {
        app.world().resource::<LocalPlayers>().players()[0]
            .wish
            .vehicle
            .is_some()
    };
    play(&mut app, &mut phone, "the phone takes a kart", takes).await;
    let front = app.world().resource::<Front>();
    assert_eq!(*front, Front::Garage(Rack::Vehicles));
    phone.ask(Ask::Start);
    let races = |app: &App| *app.world().resource::<State<Screen>>().get() == Screen::Race;
    play(&mut app, &mut phone, "the race starts", races).await;
    assert_eq!(phone.menus.last(), Some(&Menu::Closed), "in a race");
}
