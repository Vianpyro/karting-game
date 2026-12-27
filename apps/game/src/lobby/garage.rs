//! Where each player takes a vehicle, from a shelf that shows what they are good at.

use bevy::camera::RenderTarget;
use bevy::ecs::system::SystemParam;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use protocol::pairing::PhoneKey;
use sim::{Grid, GridSize, Quality, Race, Vehicle};
use sound::Touch;
use track::GRID_PLACES;

use super::demo::Demo;
use super::front::{Goal, Way, line};
use super::hands::way;
use super::preview::Stills;
use super::steps::cards;
use super::{Format, Front, Touched, people};
use crate::Screen;
use crate::cardboard::{self, Kit, Workbench};
use crate::devices::Device;
use crate::direct::Direct;
use crate::paint::INK;
use crate::phones::Phones;
use crate::players::{Control, LocalPlayers};
use crate::scenery::turntable::Turntable;
use crate::settings::{Previews, Settings};
use crate::table::Table;
use crate::texts::LobbyTexts;
use crate::views::{Arrange, lens};

/// Between two karts of the shelf, in metres.
const GAP: f32 = 8.0;
const HOLES: u8 = sim::Character::MOST;
const PEG: Color = Color::srgb_u8(226, 69, 44);
const _: () = assert!(
    Vehicle::ALL.len() <= GRID_PLACES,
    "each vehicle of the shelf stands on a place of the grid"
);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Shelf>()
        .add_systems(
            Update,
            (lean, stock, film, seat)
                .chain()
                .after(super::act)
                .after(super::Build)
                .before(Arrange)
                .run_if(in_state(Screen::Lobby))
                .run_if(resource_exists::<Table>),
        )
        .add_systems(OnExit(Screen::Lobby), |mut shelf: ResMut<Shelf>| {
            *shelf = Shelf::Closed;
        });
}

/// The karts behind the cards. Each one is at rest, driven by the first player who took it.
#[derive(Default, Resource)]
pub(crate) enum Shelf {
    #[default]
    Closed,
    Open {
        race: Box<Race>,
        /// Who is seen in each vehicle, by their places.
        drivers: Vec<(usize, Vehicle)>,
    },
}

/// Through which a vehicle is seen.
#[derive(Component)]
struct Window(Vehicle);

/// Films the vehicle of a window.
#[derive(Component)]
struct Portrait {
    vehicle: Vehicle,
    size: UVec2,
}

/// The players who took this vehicle, by their numbers.
#[derive(Component)]
struct Riders {
    vehicle: Vehicle,
    places: Vec<usize>,
}

/// The one a press reaches from another one.
pub(super) fn beside(vehicle: Vehicle, way: Way, format: Format) -> Option<Vehicle> {
    let all = Vehicle::ALL;
    let at = all.iter().position(|one| *one == vehicle)?;
    let line = line(all.len(), format.columns());
    let next = match way {
        Way::Left => at.checked_sub(1)?,
        Way::Right => at + 1,
        Way::Up => at.checked_sub(line)?,
        Way::Down => at + line,
    };
    all.get(next).copied()
}

pub(super) fn spawn(
    kit: &Kit,
    place: &mut ChildSpawnerCommands,
    format: Format,
    texts: &LobbyTexts,
) {
    place.spawn((kit.text(texts.garage, 5.4), TextLayout::no_wrap()));
    let goals: Vec<_> = Vehicle::ALL.iter().copied().map(Goal::Vehicle).collect();
    cards(kit, place, format, &goals, |card, at| {
        vehicle(kit, card, format, Vehicle::ALL[at], texts);
    });
}

fn vehicle(
    kit: &Kit,
    card: &mut ChildSpawnerCommands,
    format: Format,
    vehicle: Vehicle,
    texts: &LobbyTexts,
) {
    let (title, size) = match format {
        Format::Wide => (3.8, 2.5),
        Format::Square => (2.6, 1.9),
        Format::Tall => (2.6, 1.8),
    };
    let share = Node {
        flex_grow: 1.0,
        flex_basis: vmin(0),
        min_width: vmin(0),
        min_height: vmin(0),
        ..default()
    };
    let body = Node {
        flex_direction: match format {
            Format::Tall => FlexDirection::Column,
            Format::Square | Format::Wide => FlexDirection::Row,
        },
        column_gap: vmin(1.6),
        row_gap: vmin(1.4),
        ..share.clone()
    };
    let words = Node {
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        row_gap: vmin(match format {
            Format::Tall => 0.7,
            Format::Square | Format::Wide => 0.9,
        }),
        flex_shrink: 0.0,
        ..default()
    };
    let riders = Node {
        top: auto(),
        left: vmin(0.6),
        bottom: vmin(0.6),
        column_gap: vmin(0.4),
        row_gap: vmin(0.4),
        flex_wrap: FlexWrap::WrapReverse,
        ..cardboard::whole()
    };
    card.spawn(body).with_children(|body| {
        kit.hole(body, share, None, Window(vehicle), |hole| {
            let places = Vec::new();
            hole.spawn((Riders { vehicle, places }, riders));
        });
        body.spawn(words).with_children(|words| {
            kit.sticker(words, (texts.vehicle)(vehicle), title, ());
            let character = vehicle.character();
            for quality in Quality::ALL {
                let label = (texts.quality)(quality);
                pegs(kit, words, label, character.points(quality), size);
            }
        });
    });
}

/// A quality as it is counted in cribbage, with pegs in the holes of a board.
fn pegs(kit: &Kit, words: &mut ChildSpawnerCommands, label: &str, points: u8, size: f32) {
    let row = Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        column_gap: vmin(0.8),
        ..default()
    };
    let board = Node {
        padding: UiRect::axes(vmin(0.2 * size), vmin(0.16 * size)),
        column_gap: vmin(0.2 * size),
        border_radius: BorderRadius::all(vmin(0.3 * size)),
        ..default()
    };
    let hole = Node {
        width: vmin(0.56 * size),
        height: vmin(0.56 * size),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    let palette = kit.palette();
    words.spawn(row).with_children(|row| {
        row.spawn((kit.text(label, size), TextLayout::no_wrap()));
        row.spawn((board, BackgroundColor(palette.cut)))
            .with_children(|board| {
                for n in 0..HOLES {
                    let mut place = board.spawn(hole.clone());
                    if n < points {
                        let shadow =
                            BoxShadow::new(palette.shadow, vmin(0), vmin(0.25), vmin(0), vmin(0.3));
                        place.insert((BackgroundColor(PEG), shadow));
                    } else {
                        place.insert(BackgroundColor(INK.with_alpha(0.55)));
                    }
                }
            });
    });
}

/// A phone has no arrows, so its player leans it as in a turn.
fn lean(
    front: Res<Front>,
    phones: Option<Res<Phones>>,
    format: Res<Format>,
    mut players: ResMut<LocalPlayers>,
    mut leaning: Local<HashMap<PhoneKey, Way>>,
    mut touched: MessageWriter<Touched>,
) {
    let Some(phones) = phones.filter(|_| *front == Front::Garage) else {
        leaning.clear();
        return;
    };
    let keys: Vec<_> = players
        .iter()
        .filter_map(|player| match player.control {
            Control::Phone(key) => Some(key),
            Control::Holding { .. } => None,
        })
        .collect();
    for key in keys {
        let steer = phones.0.take(key).map_or(0.0, |input| input.steer.get());
        let before = leaning.get(&key).copied();
        let now = way(Vec2::new(steer, 0.0), before);
        if now == before {
            continue;
        }
        match now {
            Some(way) => leaning.insert(key, way),
            None => leaning.remove(&key),
        };
        if let Some(way) = now
            && let Some(place) = players.phone(key)
            && let Some(now) = players.vehicle(place)
            && let Some(next) = beside(now, way, *format)
        {
            players.take(place, next);
            touched.write(Touched(Touch::Move));
        }
    }
}

/// Where each player of this station is on the grid, with what they drive.
#[derive(SystemParam)]
struct Drivers<'w> {
    players: Res<'w, LocalPlayers>,
    table: Res<'w, Table>,
}

impl Drivers<'_> {
    fn all(&self) -> impl Iterator<Item = (usize, Vehicle)> {
        let vehicles = self.players.iter().map(|player| player.vehicle);
        self.table.places().zip(vehicles)
    }
}

/// One for each vehicle. Those nobody took have the driver of a place that is left.
fn drivers(taken: &[(usize, Vehicle)]) -> Vec<(usize, Vehicle)> {
    let first = |vehicle| taken.iter().find(|(_, theirs)| *theirs == vehicle);
    let used: Vec<_> = Vehicle::ALL.iter().filter_map(|v| first(*v)).collect();
    let mut left = (0..GRID_PLACES).filter(|place| used.iter().all(|(used, _)| used != place));
    let all = Vehicle::ALL.iter().copied();
    all.filter_map(|vehicle| {
        let place = first(vehicle).map(|(place, _)| *place);
        Some((place.or_else(|| left.next_back())?, vehicle))
    })
    .collect()
}

/// Lines them up before the start.
fn line_up(at_rest: &Race, drivers: &[(usize, Vehicle)]) -> Race {
    let mut vehicles: Vec<_> = (0..GRID_PLACES).map(Vehicle::of_place).collect();
    for (place, vehicle) in drivers {
        vehicles[*place] = *vehicle;
    }
    let grid = Grid::filled(vehicles, GridSize::FULL);
    let mut race = at_rest.with(grid);
    let seen = |place: usize| drivers.iter().position(|(driver, _)| *driver == place);
    for kart in GridSize::FULL.karts() {
        // Those that are not seen wait behind.
        let rank = seen(kart.index()).unwrap_or(GRID_PLACES + kart.index());
        race.place(kart, -GAP * (rank + 1) as f32);
    }
    race
}

fn stock(
    front: Res<Front>,
    demo: Res<Demo>,
    stills: Res<Stills>,
    taken: Drivers,
    mut shelf: ResMut<Shelf>,
) {
    // The pictures of the tiles are taken with other karts.
    let running = demo.running().filter(|_| stills.are_taken());
    let Some(running) = running.filter(|_| *front == Front::Garage) else {
        if let Shelf::Open { .. } = *shelf {
            *shelf = Shelf::Closed;
        }
        return;
    };
    let now = drivers(&taken.all().collect::<Vec<_>>());
    let is_known = matches!(&*shelf, Shelf::Open { drivers, .. } if *drivers == now);
    if !is_known {
        *shelf = Shelf::Open {
            race: Box::new(line_up(running.at_rest(), &now)),
            drivers: now,
        };
    }
}

/// A camera for each window, as long as the shelf is open.
fn film(
    mut commands: Commands,
    shelf: Res<Shelf>,
    settings: Res<Settings>,
    windows: Query<(Entity, &Window, &ComputedNode)>,
    mut portraits: Query<(Entity, &Portrait, &mut Turntable)>,
    mut images: ResMut<Assets<Image>>,
) {
    let Shelf::Open { drivers, .. } = &*shelf else {
        for (portrait, ..) in &portraits {
            commands.entity(portrait).despawn();
        }
        return;
    };
    let place_of = |vehicle| {
        let theirs = drivers.iter().find(|(_, one)| *one == vehicle);
        theirs.map(|(place, _)| *place)
    };
    let turns = settings.previews == Previews::Moving;
    for (window, Window(vehicle), node) in &windows {
        let size = node.size().as_uvec2();
        let Some(place) = place_of(*vehicle).filter(|_| size.min_element() > 0) else {
            continue;
        };
        let wanted = Turntable {
            place,
            vehicle: *vehicle,
            turns,
        };
        let known = portraits
            .iter_mut()
            .find(|(_, one, _)| one.vehicle == *vehicle);
        if let Some((camera, portrait, mut turntable)) = known {
            if portrait.size == size {
                turntable.set_if_neq(wanted);
                continue;
            }
            commands.entity(camera).despawn();
        }
        let format = TextureFormat::Bgra8UnormSrgb;
        let picture = images.add(Image::new_target_texture(size.x, size.y, format, None));
        commands.spawn((
            DespawnOnExit(Screen::Lobby),
            Portrait {
                vehicle: *vehicle,
                size,
            },
            wanted,
            Direct,
            lens(),
            RenderTarget::from(picture.clone()),
            Camera {
                order: -2,
                ..default()
            },
        ));
        let node = Node {
            border_radius: BorderRadius::all(vmin(0.8)),
            ..cardboard::whole()
        };
        commands
            .entity(window)
            .with_child((ImageNode::new(picture), node, ZIndex(-1)));
    }
}

/// Puts the number of each player on what they drive.
fn seat(
    mut commands: Commands,
    drivers: Drivers,
    bench: Workbench,
    mut riders: Query<(Entity, &mut Riders)>,
) {
    let all: Vec<_> = drivers.all().collect();
    let kit = bench.kit();
    for (row, mut riders) in &mut riders {
        let theirs = all.iter().filter(|(_, vehicle)| *vehicle == riders.vehicle);
        let places: Vec<_> = theirs.map(|(place, _)| *place).collect();
        if places == riders.places {
            continue;
        }
        commands
            .entity(row)
            .despawn_children()
            .with_children(|row| {
                for place in &places {
                    people::badge(&kit, row, Some(*place));
                }
            });
        riders.places = places;
    }
}

/// Who a device chooses for. One that nobody holds chooses for the first player.
pub(super) fn chooser(players: &LocalPlayers, device: Device) -> usize {
    let holds = |device| players.iter().position(|player| player.holds(device));
    let other = match device {
        Device::Keyboard(half) => Some(Device::Keyboard(half.other())),
        Device::Gamepad(_) => None,
    };
    holds(device).or_else(|| holds(other?)).unwrap_or(0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use Vehicle::{Clockwork, Racer, Soapbox, Tractor};

    use super::super::preview::tests::{SIZE, menu_of};
    use super::*;
    use crate::devices::Half;
    use crate::direct::tests::develop;
    use crate::settings::Theme;
    use bevy::ui::UiGlobalTransform;

    const LEFT: Device = Device::Keyboard(Half::Left);
    const RIGHT: Device = Device::Keyboard(Half::Right);

    #[test]
    fn arrows_reach_every_vehicle() {
        for format in [Format::Wide, Format::Square, Format::Tall] {
            let mut reached = vec![Vehicle::ALL[0]];
            let mut at = 0;
            while let Some(from) = reached.get(at).copied() {
                at += 1;
                for way in [Way::Left, Way::Right, Way::Up, Way::Down] {
                    let next = beside(from, way, format).filter(|next| !reached.contains(next));
                    reached.extend(next);
                }
            }
            assert_eq!(reached.len(), Vehicle::ALL.len(), "{format:?}");
        }
        assert_eq!(beside(Clockwork, Way::Left, Format::Wide), None);
        assert_eq!(beside(Clockwork, Way::Down, Format::Wide), Some(Racer));
        assert_eq!(beside(Tractor, Way::Up, Format::Wide), Some(Soapbox));
    }

    #[test]
    fn each_device_chooses_for_its_player() {
        let pads = [1, 2].map(|n| Device::Gamepad(Entity::from_raw_u32(n).unwrap()));
        let mut players = LocalPlayers::default();
        players.toggle(pads[0]);
        players.toggle(RIGHT);
        assert_eq!([pads[0], RIGHT].map(|d| chooser(&players, d)), [0, 1]);
        assert_eq!(chooser(&players, LEFT), 1, "nobody else has the keyboard");
        assert_eq!(chooser(&players, pads[1]), 0);
        players.toggle(LEFT);
        assert_eq!([RIGHT, LEFT].map(|d| chooser(&players, d)), [1, 2]);
    }

    #[test]
    fn each_vehicle_has_a_driver_of_its_own() {
        let alone = drivers(&[]);
        assert_eq!(
            alone,
            [(9, Clockwork), (8, Soapbox), (7, Racer), (6, Tractor)]
        );
        let same: Vec<_> = (0..GRID_PLACES).map(|place| (place, Racer)).collect();
        let crowd = drivers(&same);
        assert_eq!(
            crowd,
            [(9, Clockwork), (8, Soapbox), (0, Racer), (7, Tractor)]
        );
    }

    #[test]
    fn the_shelf_shows_what_players_take() {
        let mut app = menu_of(Theme::Light, |settings| settings.previews = Previews::Still);
        app.world_mut().resource_mut::<LocalPlayers>().toggle(LEFT);
        *app.world_mut().resource_mut::<Front>() = Front::Garage;
        let before = develop(&mut app).pixels;
        app.world_mut()
            .resource_mut::<LocalPlayers>()
            .take(0, Tractor);
        let after = develop(&mut app).pixels;

        let world = app.world_mut();
        let mut windows = world.query::<(&Window, &ComputedNode, &UiGlobalTransform)>();
        assert_eq!(windows.iter(world).count(), Vehicle::ALL.len());
        // The others may show a neighbour that changed.
        let changed = [Clockwork, Tractor];
        for (Window(vehicle), node, at) in windows
            .iter(world)
            .filter(|(one, ..)| changed.contains(&one.0))
        {
            let place = Rect::from_center_size(at.translation, node.size());
            let (mut seen, mut changed) = (0, 0);
            for (n, (a, b)) in before.chunks(4).zip(after.chunks(4)).enumerate() {
                let at = UVec2::new(n as u32 % SIZE.x, n as u32 / SIZE.x);
                if place.contains(at.as_vec2()) {
                    seen += 1;
                    changed += usize::from(a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 6));
                }
            }
            let share = changed as f32 / seen as f32;
            assert!(share > 0.1, "{vehicle:?}: {share}");
        }

        *app.world_mut().resource_mut::<Front>() = Front::default();
        app.update();
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&Portrait>().iter(world).count(), 0);
    }
}
