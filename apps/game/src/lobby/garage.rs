//! Where each player takes a vehicle and a driver, from two shelves. The first one shows what the
//! vehicles are good at.

use std::sync::Arc;
use std::time::Duration;

use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use sim::{Driver, Entrant, Grid, GridSize, Quality, Race, Vehicle};
use track::{GRID_PLACES, Track};

use super::demo::Demo;
use super::front::{Goal, Pick, Rack, Way, line};
use super::hands::Target;
use super::portraits::Album;
use super::preview::{Preview, Stills, Subject, film as film_tiles};
use super::steps::{cards, share};
use super::{Format, Front, people};
use crate::Screen;
use crate::cardboard::{self, Kit, Workbench};
use crate::devices::Device;
use crate::direct::Direct;
use crate::dress::dress;
use crate::paint::INK;
use crate::players::{Controller, LocalPlayers};
use crate::scenery::turntable::{Framing, Turntable};
use crate::settings::{Look, Previews, Settings};
use crate::table::Table;
use crate::texts::LobbyTexts;
use crate::views::{Arrange, lens};

/// Between two karts of a shelf, in metres.
const GAP: f32 = 8.0;
const HOLES: u8 = sim::Character::MOST;
const PEG: Color = Color::srgb_u8(226, 69, 44);
const _: () = assert!(
    Vehicle::ALL.len() <= GRID_PLACES && Driver::ALL.len() <= GRID_PLACES,
    "each kart of a shelf stands on a place of the grid"
);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Shelf>()
        .add_systems(
            Update,
            (stock, film, seat)
                .chain()
                .after(super::act)
                .after(super::Build)
                .after(film_tiles)
                .before(Arrange)
                .run_if(in_state(Screen::Lobby))
                .run_if(resource_exists::<Table>),
        )
        .add_systems(OnExit(Screen::Lobby), |mut shelf: ResMut<Shelf>| {
            *shelf = Shelf::Closed;
        });
}

/// Karts at rest in the light. Each one shows what a card offers, as the first player who took it has
/// it, or what a player has.
#[derive(Default, Resource)]
pub(crate) enum Shelf {
    #[default]
    Closed,
    Open {
        race: Box<Race>,
        /// The places that are filmed, and their entrants.
        stands: Vec<(usize, Entrant)>,
    },
}

/// Through which this is seen.
#[derive(Component)]
struct Window(Pick);

/// Films what is behind a window.
#[derive(Component)]
struct Portrait {
    pick: Pick,
    size: UVec2,
}

/// The players who took this, by their numbers.
#[derive(Component)]
struct Takers {
    pick: Pick,
    places: Vec<usize>,
}

/// The one a press reaches from another one.
pub(super) fn beside(pick: Pick, way: Way, format: Format) -> Option<Pick> {
    let all = pick.rack().picks();
    let at = all.iter().position(|one| *one == pick)?;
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
    rack: Rack,
    texts: &LobbyTexts,
) {
    let tabs = Node {
        column_gap: vmin(3),
        align_items: AlignItems::Center,
        ..default()
    };
    place.spawn(tabs).with_children(|tabs| {
        for tab in Rack::ALL {
            let label = match tab {
                Rack::Vehicles => texts.karts,
                Rack::Drivers => texts.drivers,
            };
            if tab == rack {
                tabs.spawn((
                    Target(Goal::Rack(tab)),
                    kit.text(label, 5.4),
                    TextLayout::no_wrap(),
                ));
            } else {
                kit.button(tabs, label, Goal::Rack(tab), ());
            }
        }
    });
    let picks = rack.picks();
    let goals: Vec<_> = picks.iter().copied().map(Goal::Pick).collect();
    cards(kit, place, format, &goals, |card, at| match picks[at] {
        Pick::Vehicle(one) => vehicle(kit, card, format, one, texts),
        Pick::Driver(one) => driver(kit, card, format, one, texts),
    });
}

/// What is offered, with the numbers of those who took it.
fn window(
    kit: &Kit,
    place: &mut ChildSpawnerCommands,
    pick: Pick,
    inside: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let takers = Node {
        top: auto(),
        left: vmin(0.6),
        bottom: vmin(0.6),
        column_gap: vmin(0.4),
        row_gap: vmin(0.4),
        flex_wrap: FlexWrap::WrapReverse,
        ..cardboard::whole()
    };
    kit.hole(place, share(), None, Window(pick), |hole| {
        let places = Vec::new();
        hole.spawn((Takers { pick, places }, takers));
        inside(hole);
    });
}

fn driver(
    kit: &Kit,
    card: &mut ChildSpawnerCommands,
    format: Format,
    driver: Driver,
    texts: &LobbyTexts,
) {
    let size = match format {
        Format::Wide => 2.9,
        Format::Square => 1.9,
        Format::Tall => 2.4,
    };
    let name = |place: &mut ChildSpawnerCommands, node: Node| {
        place.spawn(node).with_children(|name| {
            kit.sticker(name, (texts.driver)(driver), size, ());
        });
    };
    let pick = Pick::Driver(driver);
    // Below it, the name would leave no room to the driver in a square window.
    if format == Format::Tall {
        let corner = Node {
            position_type: PositionType::Absolute,
            right: vmin(1.2),
            bottom: vmin(0.7),
            ..default()
        };
        window(kit, card, pick, |hole| name(hole, corner));
        return;
    }
    window(kit, card, pick, |_| {});
    let below = Node {
        justify_content: JustifyContent::Center,
        ..default()
    };
    name(card, below);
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
    let body = Node {
        flex_direction: match format {
            Format::Tall => FlexDirection::Column,
            Format::Square | Format::Wide => FlexDirection::Row,
        },
        column_gap: vmin(1.6),
        row_gap: vmin(0.4),
        ..share()
    };
    let words = Node {
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        row_gap: vmin(match format {
            Format::Tall => 0.5,
            Format::Square => 0.9,
            Format::Wide => 0.4,
        }),
        flex_shrink: 0.0,
        ..default()
    };
    card.spawn(body).with_children(|body| {
        window(kit, body, Pick::Vehicle(vehicle), |_| {});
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

/// One for each card of the shelf. What nobody took is shown on a place that is left, with the
/// kart of the first player under each driver.
fn stands(rack: Rack, taken: &[(usize, Entrant)]) -> Vec<(usize, Entrant)> {
    let picks = rack.picks();
    let first = |pick| taken.iter().find(|(_, one)| rack.pick_of(*one) == pick);
    let used: Vec<_> = picks.iter().filter_map(|pick| first(*pick)).collect();
    let mut left = (0..GRID_PLACES).filter(|place| used.iter().all(|(used, _)| used != place));
    let usual = taken
        .first()
        .map_or(Vehicle::ALL[0], |(_, one)| one.vehicle);
    let offered = |pick| {
        first(pick).copied().or_else(|| {
            let place = left.next_back()?;
            let entrant = match pick {
                Pick::Vehicle(vehicle) => Entrant {
                    vehicle,
                    ..Entrant::of_place(place)
                },
                Pick::Driver(driver) => Entrant {
                    vehicle: usual,
                    driver,
                },
            };
            Some((place, entrant))
        })
    };
    picks.iter().copied().filter_map(offered).collect()
}

/// Where the sun shines on the side of a kart that is filmed. The brightest place comes first, then
/// those whose road goes the most in the same way, which are lit alike. Each one is told by how far
/// it is from the start line.
fn spots(track: &Track, sun: Vec3, is_clear: impl Fn(Vec3, Vec3) -> bool) -> Vec<f32> {
    struct Spot {
        at: f32,
        /// Whether the camera and the sun reach it.
        fits: (bool, bool),
        forward: Vec3,
        light: f32,
    }
    /// Further than any shadow reaches.
    const FAR: f32 = 200.0;
    /// Around a kart, which has to be wholly in the light.
    const CORNERS: [Vec3; 5] = [
        Vec3::new(-1.3, 0.2, -1.6),
        Vec3::new(1.3, 0.2, -1.6),
        Vec3::new(-1.3, 0.2, 1.6),
        Vec3::new(1.3, 0.2, 1.6),
        Vec3::new(0.0, 2.2, 0.5),
    ];
    let sun = sun.normalize_or(Vec3::Y);
    // The sun comes through the walls of a room.
    let sunward = |from: Vec3| {
        let room = track.interior();
        let far = room.map_or(FAR, |room| 0.99 * room.exit(from, sun).min(FAR));
        from + sun * far
    };
    let eye = Framing::Kart.eye(0.0).translation;
    let samples = track.samples();
    let spacing = track.length() / samples.len() as f32;
    let mut found: Vec<_> = samples
        .iter()
        .enumerate()
        .filter(|(n, _)| {
            let at = track::Spot::from(*n as f32 * spacing);
            track.way_back(at) == at
        })
        .map(|(n, road)| {
            let kart =
                Transform::from_translation(road.position).looking_to(road.forward, road.up());
            let [eye, head] = [eye, CORNERS[4]].map(|at| kart.transform_point(at));
            let is_lit = CORNERS.iter().all(|corner| {
                let corner = kart.transform_point(*corner);
                is_clear(corner, sunward(corner))
            });
            let is_seen = is_clear(eye, head);
            let light = (eye - road.position).normalize_or(Vec3::Y).dot(sun);
            Spot {
                at: n as f32 * spacing,
                fits: (is_seen, is_lit),
                forward: road.forward,
                light,
            }
        })
        .collect();
    let bright = |a: &&Spot, b: &&Spot| a.fits.cmp(&b.fits).then(a.light.total_cmp(&b.light));
    let Some(best) = found.iter().max_by(bright).map(|best| best.forward) else {
        return Vec::new();
    };
    let alike = |spot: &Spot| spot.forward.dot(best);
    found.sort_by(|a, b| b.fits.cmp(&a.fits).then(alike(b).total_cmp(&alike(a))));
    let mut spots: Vec<f32> = Vec::with_capacity(GRID_PLACES);
    for Spot { at, .. } in found {
        let is_apart = |other: &f32| {
            let gap = (at - other).abs();
            gap.min(track.length() - gap) >= GAP
        };
        if spots.len() < GRID_PLACES && spots.iter().all(is_apart) {
            spots.push(at);
        }
    }
    spots
}

fn line_up(at_rest: &Race, stands: &[(usize, Entrant)], spots: &[f32]) -> Race {
    let mut entrants: Vec<_> = (0..GRID_PLACES).map(Entrant::of_place).collect();
    for (place, entrant) in stands {
        entrants[*place] = *entrant;
    }
    let mut race = at_rest.with(Grid::filled(entrants, GridSize::FULL));
    let seen = |place: usize| stands.iter().position(|(stand, _)| *stand == place);
    let mut left = stands.len()..;
    for kart in GridSize::FULL.karts() {
        let rank = seen(kart.index()).or_else(|| left.next());
        if let Some(spot) = rank.and_then(|rank| spots.get(rank)) {
            race.place(kart, *spot);
        }
    }
    race
}

/// Where karts are in the light, on this track with this look. Finding it takes longer than a frame.
type Lit = (Arc<str>, Look, Vec<f32>);

fn stock(
    (front, demo): (Res<Front>, Res<Demo>),
    (preview, stills, album): (Res<Preview>, Res<Stills>, Res<Album>),
    (players, table): (Res<LocalPlayers>, Res<Table>),
    settings: Res<Settings>,
    mut shelf: ResMut<Shelf>,
    mut lit: Local<Option<Lit>>,
) {
    let is_party = [preview.subject(), stills.subject()].contains(&Some(Subject::Party));
    let now = match &*front {
        _ if is_party => Some(album.party.all.clone()),
        Front::Garage(rack) if stills.are_taken() => {
            Some(stands(*rack, &players.entrants(table.places())))
        }
        _ => None,
    };
    let (Some(running), Some(now)) = (demo.running(), now) else {
        if let Shelf::Open { .. } = *shelf {
            *shelf = Shelf::Closed;
        }
        return;
    };
    let is_known = matches!(&*shelf, Shelf::Open { stands, .. } if *stands == now);
    if !is_known {
        let at_rest = running.at_rest();
        let (source, look) = (running.source(), settings.look());
        let known = lit
            .take()
            .filter(|(track, seen, _)| track == source && *seen == look);
        let (.., spots) = lit.insert(known.unwrap_or_else(|| {
            let sun = dress(look).light.from;
            let spots = spots(at_rest.track(), sun, |from, to| running.is_clear(from, to));
            (source.clone(), look, spots)
        }));
        *shelf = Shelf::Open {
            race: Box::new(line_up(at_rest, &now, spots)),
            stands: now,
        };
    }
}

/// A camera for each window of the shelf that is seen.
fn film(
    mut commands: Commands,
    (front, shelf): (Res<Front>, Res<Shelf>),
    (stills, settings): (Res<Stills>, Res<Settings>),
    windows: Query<(Entity, &Window, &ComputedNode)>,
    mut portraits: Query<(Entity, &Portrait, &mut Turntable, &mut Camera)>,
    mut images: ResMut<Assets<Image>>,
) {
    let seen = match (&*front, &*shelf) {
        (Front::Garage(rack), Shelf::Open { stands, .. }) => Some((*rack, stands)),
        _ => None,
    };
    // The players pose there for a moment, and the windows keep what they show.
    let is_lent = stills.subject() == Some(Subject::Party);
    for (id, portrait, _, camera) in &mut portraits {
        camera
            .map_unchanged(|camera| &mut camera.is_active)
            .set_if_neq(!is_lent);
        if seen.is_none_or(|(rack, _)| portrait.pick.rack() != rack) {
            commands.entity(id).despawn();
        }
    }
    let Some((rack, stands)) = seen.filter(|_| !is_lent) else {
        return;
    };
    let turns = (settings.previews == Previews::Moving).then_some(Duration::ZERO);
    for (window, Window(pick), node) in &windows {
        let size = node.size().as_uvec2();
        let stand = stands.iter().find(|(_, one)| rack.pick_of(*one) == *pick);
        let Some((place, entrant)) = stand.filter(|_| size.min_element() > 0) else {
            continue;
        };
        let wanted = Turntable {
            place: *place,
            vehicle: entrant.vehicle,
            framing: match rack {
                Rack::Vehicles => Framing::Kart,
                Rack::Drivers => Framing::Driver,
            },
            turns,
        };
        let known = portraits.iter_mut().find(|(_, one, ..)| one.pick == *pick);
        if let Some((camera, portrait, mut turntable, _)) = known {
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
            Portrait { pick: *pick, size },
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

/// Puts the number of each player on what they took.
fn seat(
    mut commands: Commands,
    (players, table): (Res<LocalPlayers>, Res<Table>),
    bench: Workbench,
    mut takers: Query<(Entity, &mut Takers)>,
) {
    let all = players.entrants(table.places());
    let kit = bench.kit();
    for (row, mut takers) in &mut takers {
        let rack = takers.pick.rack();
        let theirs = all
            .iter()
            .filter(|(_, one)| rack.pick_of(*one) == takers.pick);
        let places: Vec<_> = theirs.map(|(place, _)| *place).collect();
        if places == takers.places {
            continue;
        }
        // A whole room can have the same kart.
        let size = if places.len() > 4 { 2.8 } else { people::BADGE };
        commands
            .entity(row)
            .despawn_children()
            .with_children(|row| {
                for place in &places {
                    people::badge(&kit, row, Some(*place), size);
                }
            });
        takers.places = places;
    }
}

/// Who this chooses for. What nobody holds chooses for the first player.
pub(super) fn chooser(players: &LocalPlayers, by: Controller) -> usize {
    player_of(players, by).unwrap_or(0)
}

/// Both halves of the keyboard are for its only player.
pub(super) fn player_of(players: &LocalPlayers, by: Controller) -> Option<usize> {
    let holds = |device| players.holding(device);
    match by {
        Controller::Device(Device::Keyboard(half)) => {
            holds(Device::Keyboard(half)).or_else(|| holds(Device::Keyboard(half.other())))
        }
        Controller::Device(pad) => holds(pad),
        Controller::Phone(key) => players.phone(key),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use Vehicle::{Clockwork, Racer, Soapbox, Tractor};
    use protocol::pairing::PhoneKey;
    use sim::Wish;

    use super::super::preview::tests::{SIZE, menu_of};
    use super::*;
    use crate::devices::Half;
    use crate::direct::tests::develop;
    use crate::settings::Theme;
    use bevy::ui::UiGlobalTransform;

    const LEFT: Device = Device::Keyboard(Half::Left);
    const RIGHT: Device = Device::Keyboard(Half::Right);

    #[test]
    fn arrows_reach_everything_on_a_shelf() {
        let formats = [Format::Wide, Format::Square, Format::Tall];
        for (format, rack) in formats.into_iter().flat_map(|f| Rack::ALL.map(|r| (f, r))) {
            let picks = rack.picks();
            let mut reached = vec![picks[0]];
            let mut at = 0;
            while let Some(from) = reached.get(at).copied() {
                at += 1;
                for way in [Way::Left, Way::Right, Way::Up, Way::Down] {
                    let next = beside(from, way, format).filter(|next| !reached.contains(next));
                    reached.extend(next);
                }
            }
            assert_eq!(reached.len(), picks.len(), "{format:?} {rack:?}");
        }
        let from = |one, way| beside(Pick::Vehicle(one), way, Format::Wide);
        assert_eq!(from(Clockwork, Way::Left), None);
        assert_eq!(from(Clockwork, Way::Down), Some(Pick::Vehicle(Racer)));
        assert_eq!(from(Tractor, Way::Up), Some(Pick::Vehicle(Soapbox)));
    }

    #[test]
    fn each_device_chooses_for_its_player() {
        let pads = [1, 2].map(|n| Device::Gamepad(Entity::from_raw_u32(n).unwrap()));
        let phones = [1, 2].map(|n| PhoneKey::new([n; 16]));
        let mut players = LocalPlayers::default();
        let who = |players: &_, device| chooser(players, Controller::Device(device));
        players.join(pads[0], Wish::default());
        players.join(RIGHT, Wish::default());
        assert_eq!([pads[0], RIGHT].map(|d| who(&players, d)), [0, 1]);
        assert_eq!(who(&players, LEFT), 1, "nobody else has the keyboard");
        assert_eq!(who(&players, pads[1]), 0);
        players.join(LEFT, Wish::default());
        assert_eq!([RIGHT, LEFT].map(|d| who(&players, d)), [1, 2]);
        players.follow_phones(&phones[..1]);
        let choosers = phones.map(|key| chooser(&players, Controller::Phone(key)));
        assert_eq!(choosers, [3, 0]);
    }

    #[test]
    fn each_card_shows_what_it_offers_on_a_place_of_its_own() {
        let same: Vec<_> = (0..GRID_PLACES)
            .map(|place| {
                let vehicle = Racer;
                (
                    place,
                    Entrant {
                        vehicle,
                        ..Entrant::of_place(0)
                    },
                )
            })
            .collect();
        for rack in Rack::ALL {
            for taken in [&[][..], &same] {
                let stands = stands(rack, taken);
                let shown: Vec<_> = stands.iter().map(|(_, one)| rack.pick_of(*one)).collect();
                assert_eq!(shown, rack.picks());
                let mut places: Vec<_> = stands.iter().map(|(place, _)| *place).collect();
                places.sort_unstable();
                places.dedup();
                assert_eq!(places.len(), shown.len(), "{rack:?}");
                if let Some(first) = taken.first() {
                    assert!(stands.contains(first), "{rack:?}");
                }
            }
        }
        let drivers = stands(Rack::Drivers, &same[..1]);
        assert!(drivers.iter().all(|(_, one)| one.vehicle == Racer));
    }

    #[test]
    fn the_sun_shines_alike_on_the_whole_shelf() {
        let track = Track::parse(include_str!("../../../../tracks/house.toml")).unwrap();
        let space = sound::Space::new(shapes::solids(&track));
        let is_clear = |from: Vec3, to: Vec3| {
            let way = to - from;
            let hit = space.hit(from, way.normalize(), way.length());
            hit.is_none()
        };
        for look in [Look::Workshop, Look::Night, Look::Flat] {
            let sun = dress(look).light.from.normalize();
            let spots = spots(&track, sun, is_clear);
            assert_eq!(spots.len(), GRID_PLACES);
            let mut ways: Vec<Vec3> = Vec::new();
            for (n, at) in spots.iter().enumerate() {
                let samples = track.samples();
                let nearest = (at / track.length() * samples.len() as f32).round() as usize;
                let road = &samples[nearest % samples.len()];
                let head = road.position + road.up() * 1.5;
                let far = 0.99 * track.interior().unwrap().exit(head, sun);
                assert!(is_clear(head, head + sun * far), "{at} in {look:?}");
                ways.push(road.forward);
                let others = &spots[..n];
                assert!(others.iter().all(|other| (at - other).abs() >= GAP), "{at}");
            }
            let turned = ways
                .iter()
                .map(|way| way.angle_between(ways[0]).to_degrees());
            let most = turned.fold(0.0, f32::max);
            assert!(most < 30.0, "{most} degrees in {look:?}");
        }
    }

    /// How much of each window changed, once the first player chose this.
    fn changed_by(app: &mut App, pick: Pick) -> Vec<(Pick, f32)> {
        *app.world_mut().resource_mut::<Front>() = Front::Garage(pick.rack());
        let before = develop(app).pixels;
        app.world_mut().resource_mut::<LocalPlayers>().take(0, pick);
        let after = develop(app).pixels;
        let world = app.world_mut();
        let mut windows = world.query::<(
            &Window,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
        )>();
        let seen = windows.iter(world).filter(|(.., shown)| shown.get());
        seen.map(|(Window(pick), node, at, _)| {
            let place = Rect::from_center_size(at.translation, node.size());
            let (mut all, mut changed) = (0, 0);
            for (n, (a, b)) in before.chunks(4).zip(after.chunks(4)).enumerate() {
                let at = UVec2::new(n as u32 % SIZE.x, n as u32 / SIZE.x);
                if place.contains(at.as_vec2()) {
                    all += 1;
                    changed += usize::from(a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 6));
                }
            }
            (*pick, changed as f32 / all as f32)
        })
        .collect()
    }

    #[test]
    fn a_shelf_shows_what_players_take() {
        let mut app = menu_of(Theme::Light, |settings| settings.previews = Previews::Still);
        app.world_mut()
            .resource_mut::<LocalPlayers>()
            .join(LEFT, Wish::default());
        for pick in [Pick::Vehicle(Tractor), Pick::Driver(Driver::Wizard)] {
            let rack = pick.rack();
            let place = app.world().resource::<Table>().places().start;
            let before = rack.pick_of(Wish::default().at(place));
            let changes = changed_by(&mut app, pick);
            assert_eq!(changes.len(), rack.picks().len());
            // The virtual graphics card of the macOS runners draws no kart, as in set.rs.
            let least = if cfg!(target_os = "macos") { 0.01 } else { 0.1 };
            // The others may show a neighbour that changed.
            for (one, share) in changes {
                assert!(
                    one != before && one != pick || share > least,
                    "{one:?}: {share}"
                );
            }
            let world = app.world_mut();
            let portraits = world.query::<&Portrait>().iter(world).count();
            assert_eq!(portraits, rack.picks().len(), "only this shelf is filmed");
        }

        *app.world_mut().resource_mut::<Front>() = Front::default();
        app.update();
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&Portrait>().iter(world).count(), 0);
    }
}
