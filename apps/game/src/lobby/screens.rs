//! Looks at every screen of the menu, in every shape of window.

use std::time::{Duration, Instant};

use bevy::ecs::system::RunSystemOnce;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiGlobalTransform;
use bevy::window::PrimaryWindow;
use net::testing::start_server;
use protocol::invitation::RoomRequest;

use super::front::Goal;
use super::hands::{Hand, Hands, Pointer, Target};
use super::people::Panel;
use super::{Answer, Card, Draft, Entrance, Front, Then, Tile, plugin};
use crate::choice::tests::offer_of;
use crate::choice::{Offer, Steps};
use crate::devices::{Device, Half};
use crate::direct::tests::{develop, snap, studio_of};
use crate::menu::Page;
use crate::players::LocalPlayers;
use crate::settings::{Settings, Theme};
use crate::table::{Server, Standing, Table};
use crate::texts::Language;
use crate::{Screen, engine, menu, race};

fn game(size: UVec2, language: Language, theme: Theme) -> App {
    game_with(offer_of(1, Steps::OnlyChoices), size, language, theme)
}

fn game_with(offer: Offer, size: UVec2, language: Language, theme: Theme) -> App {
    let mut app = studio_of(size, engine::plugins());
    app.init_state::<Screen>()
        .insert_resource(offer)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
        .insert_resource(Settings::in_language(language).in_theme(theme))
        .insert_resource(Server("http://127.0.0.1:9".into()))
        .add_plugins((race::plugin, plugin, menu::plugin));
    app.finish();
    app.cleanup();
    app.update();
    app.update();
    app
}

fn screens() -> [(Front, Hand); 7] {
    [
        (Front::Tiles(Tile::Play), Hand::Keyboard),
        (Front::Tiles(Tile::Online(Entrance::Join)), Hand::Keyboard),
        (Front::Settings(Page::Game.first()), Hand::Keyboard),
        (Front::Settings(Page::Sound.first()), Hand::Keyboard),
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
fn crowd(app: &mut App) {
    let world = app.world_mut();
    let pads: Vec<_> = (0..8).map(|_| world.spawn_empty().id()).collect();
    let mut players = world.resource_mut::<LocalPlayers>();
    let halves = [Half::Left, Half::Right].map(Device::Keyboard);
    for device in halves
        .into_iter()
        .chain(pads.into_iter().map(Device::Gamepad))
    {
        players.toggle(device);
        players.change_acceleration(device);
    }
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
        crowd(&mut app);
        for (front, hand) in screens() {
            show(&mut app, front.clone(), hand);
            check(&mut app, &format!("{front:?} at {size}, {language:?}"));
        }
    }
}

fn check(app: &mut App, on: &str) {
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

/// The steps with every number of cards that changes how they are arranged.
fn check_steps(size: UVec2) {
    for (cups, language) in [
        (1, Language::French),
        (2, Language::English),
        (4, Language::French),
        (6, Language::French),
        (7, Language::English),
    ] {
        let offer = offer_of(cups, Steps::All);
        let mut app = game_with(offer, size, language, Theme::Light);
        crowd(&mut app);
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
        crowd(&mut app);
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
            show(&mut app, Front::default(), Hand::Keyboard);
            let on = format!("{:?} at {size}, {language:?}", standing(&app));
            check(&mut app, &on);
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
    check_texts(UVec2::new(1280, 800));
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
        Goal::Stay,
        Goal::Leave,
        Goal::Back,
    ];
    for goal in wanted.into_iter().chain(rows.map(Goal::Row)).chain(letters) {
        assert!(reached.contains(&goal), "{goal:?}");
    }
}
