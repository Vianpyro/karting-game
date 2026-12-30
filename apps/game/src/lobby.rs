//! The menu: tiles that start a race, go online or open the settings. The players and the QR code
//! stay beside whatever takes the place of the tiles.

mod album;
mod band;
mod code;
mod curtain;
pub(crate) mod demo;
mod draw;
mod front;
pub(crate) mod garage;
pub(crate) mod growth;
mod hands;
mod help;
mod leave;
mod people;
mod portraits;
pub(crate) mod preview;
mod releases;
pub(crate) mod results;
#[cfg(test)]
mod screens;
mod steps;
mod tiles;

use std::sync::Arc;
use std::time::Duration;

use bevy::clipboard::Clipboard;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::{CursorMoved, PrimaryWindow, WindowCloseRequested};
use protocol::invitation::{RoomCode, RoomRequest};
use protocol::pairing;
use protocol::room::Wait;
use sound::Touch;
use track::CupId;

use crate::Screen;
use crate::cardboard::{self, Lift, Mark, Pace, Sheet, Workbench};
use crate::choice::{self, Offer};
use crate::devices::{Device, Devices};
use crate::direct::Direct;
use crate::menu::{self, Page};
use crate::paint::GameFont;
use crate::phones::Phones;
use crate::players::{Controller, LocalPlayers};
use crate::race::Follow;
use crate::races::{Album, Projector, Races, Souvenir};
use crate::settings::{Settings, Theme};
use crate::sound::Cards;
use crate::table::{Server, Standing, Table};
use crate::texts::Language;
use crate::versions::{self, DOWNLOAD, Versions};
use draw::Draw;
use front::{Act, Around, Columns, HOLD, LEAF, Offered, Order, Room};
pub use front::{Answer, Card, Draft, Entrance, Front, Rack, Tile};
pub(crate) use front::{Goal, Pick};
use hands::{Events, Hand, Hands};
pub(crate) use hands::{Pointer, Target};
use results::Results;

pub fn plugin(app: &mut App) {
    // It writes on each camera, and would find those of the menu removed.
    #[cfg(feature = "workshop")]
    app.configure_sets(
        Update,
        Build.after(bevy::dev_tools::render_debug::update_overlay),
    );
    choice::read_catalogue(app.world_mut());
    app.add_plugins((cardboard::plugin, preview::plugin, garage::plugin))
        .add_plugins((growth::plugin, results::plugin, versions::plugin))
        .init_resource::<LocalPlayers>()
        .init_resource::<GameFont>()
        .init_resource::<Front>()
        .init_resource::<Hands>()
        .init_resource::<Format>()
        .init_resource::<Settings>()
        .init_resource::<Cards>()
        .init_resource::<Copied>()
        .init_resource::<Album>()
        .init_resource::<Projector>()
        .init_resource::<Dressing>()
        .init_resource::<Draw>()
        .add_message::<Touched>()
        .add_message::<CursorMoved>()
        .add_message::<WindowCloseRequested>()
        .add_systems(OnEnter(Screen::Lobby), (open, album::open))
        .add_systems(OnExit(Screen::Lobby), (album::close, draw::forget))
        .add_systems(
            Update,
            (
                (join, act, album::roll)
                    .chain()
                    .run_if(in_state(Screen::Lobby))
                    .before(Follow),
                (
                    measure,
                    (draw::follow, follow, write, furnish)
                        .chain()
                        .run_if(in_state(Screen::Lobby)),
                )
                    .chain()
                    .after(act)
                    .in_set(Build),
                (
                    (raise, lift, mark, help::tell).chain(),
                    (tiles::tell, tiles::shape, tiles::tell_room, count_aloud),
                    (
                        band::tell,
                        band::pin,
                        results::post,
                        draw::light,
                        draw::tell,
                    ),
                    (code::tell, leave::tell, releases::tell, album::tell),
                    people::list.before(portraits::frame),
                    people::invite.run_if(resource_exists::<Phones>),
                )
                    .after(Follow)
                    .after(Build)
                    .run_if(in_state(Screen::Lobby)),
            )
                .run_if(resource_exists::<Table>),
        )
        .add_systems(
            Update,
            tell_phones
                .after(act)
                .run_if(resource_exists::<Phones>.and_then(resource_exists::<Table>)),
        );
}

fn tell_phones(phones: Res<Phones>, screen: Res<State<Screen>>, place: Place) {
    phones.0.show(match (screen.get(), place.room()) {
        (Screen::Lobby, Room::Guest) => pairing::Menu::Guest,
        (Screen::Lobby, _) => pairing::Menu::Open,
        _ => pairing::Menu::Closed,
    });
}

/// The menu as it is written now. What fills it comes after.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub(crate) struct Build;

/// The menu answered to a player.
#[derive(Clone, Copy, Debug, Message)]
pub(crate) struct Touched(pub(crate) Touch);

/// Whom the mouse chooses for in the garage. Without anyone, whoever acts with it.
#[derive(Default, Resource)]
struct Dressing(Option<Controller>);

/// When the code of the room was put in the clipboard.
#[derive(Default, Resource)]
struct Copied(Option<Duration>);

impl Copied {
    /// Long enough to be read.
    const TOLD: Duration = Duration::from_secs(2);

    fn is_told(&self, now: Duration) -> bool {
        self.0.is_some_and(|at| now.saturating_sub(at) < Self::TOLD)
    }
}

/// The shape of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource)]
pub(crate) enum Format {
    /// Too narrow for two tiles side by side.
    Tall,
    Square,
    #[default]
    Wide,
}

impl Format {
    fn of(size: Vec2) -> Self {
        match size.x / size.y {
            ..1.2 => Self::Tall,
            1.2..1.5 => Self::Square,
            _ => Self::Wide,
        }
    }

    fn columns(self) -> Columns {
        match self {
            Self::Tall => Columns::One,
            Self::Square | Self::Wide => Columns::Two,
        }
    }
}

fn measure(window: Query<&Window, With<PrimaryWindow>>, mut format: ResMut<Format>) {
    if let Ok(window) = window.single() {
        format.set_if_neq(Format::of(window.size()));
    }
}

/// Whoever chooses a kart hears that the race is about to start.
fn count_aloud(
    table: Res<Table>,
    mut before: Local<Option<u8>>,
    mut touched: MessageWriter<Touched>,
) {
    let now = table.view().and_then(|view| match view.wait {
        Wait::Drawing { seconds, .. } => Some(seconds),
        Wait::Gathering | Wait::Hurrying(_) => None,
    });
    if now != *before && now.is_some() {
        touched.write(Touched(Touch::Move));
    }
    *before = now;
}

fn join(
    devices: Devices,
    front: Res<Front>,
    (settings, table): (Res<Settings>, Res<Table>),
    time: Res<Time<Real>>,
    mut players: ResMut<LocalPlayers>,
    mut touched: MessageWriter<Touched>,
    mut held: Local<Vec<(Device, Duration)>>,
) {
    let now = time.elapsed();
    held.retain(|(device, since)| {
        let is_leaving = now.saturating_sub(*since) >= HOLD;
        if is_leaving {
            players.leave(*device);
            touched.write(Touched(Touch::Back));
        }
        devices.is_held(*device) && !is_leaving
    });
    // The keyboard then writes a code.
    let is_free =
        |device: &Device| !matches!((device, &*front), (Device::Keyboard(_), Front::Code(_)));
    for device in devices.joining().into_iter().filter(is_free) {
        match players.holding(device) {
            Some(player) => {
                held.push((device, now));
                if table.is_drawn() {
                    touched.write(Touched(Touch::Refused));
                    continue;
                }
                players.change_mind(player);
            }
            None => players.join(device, settings.mine),
        }
        touched.write(Touched(Touch::Press));
    }
    for device in devices.changing_option().into_iter().filter(is_free) {
        players.change_driving(device);
    }
}

/// What the menu decides about.
#[derive(SystemParam)]
struct Station<'w, 's> {
    screen: Res<'w, State<Screen>>,
    format: Res<'w, Format>,
    touched: MessageWriter<'w, Touched>,
    table: ResMut<'w, Table>,
    players: ResMut<'w, LocalPlayers>,
    settings: ResMut<'w, Settings>,
    server: Option<Res<'w, Server>>,
    offer: ResMut<'w, Offer>,
    cards: Res<'w, Cards>,
    window: Query<'w, 's, Entity, With<PrimaryWindow>>,
    closing: MessageWriter<'w, WindowCloseRequested>,
    clipboard: Option<ResMut<'w, Clipboard>>,
    copied: ResMut<'w, Copied>,
    dressing: ResMut<'w, Dressing>,
    versions: Res<'w, Versions>,
    time: Res<'w, Time<Real>>,
    races: Option<Res<'w, Races>>,
    album: ResMut<'w, Album>,
    projector: ResMut<'w, Projector>,
    results: Option<Res<'w, Results>>,
    commands: Commands<'w, 's>,
}

impl Station<'_, '_> {
    fn room(&self) -> Room {
        room(&self.table, self.server.as_deref())
    }

    fn answer(&mut self, act: Act, shown: &mut Front, hands: &Hands, now: Duration) {
        let act = match (act, &*shown) {
            (Act::Paste, Front::Code(_)) => match self.pasted_code() {
                Some(code) => Act::Enter(code),
                None => {
                    self.touched.write(Touched(Touch::Refused));
                    return;
                }
            },
            (act, _) => act,
        };
        let around = Around {
            room: self.room(),
            offered: offered(&self.offer),
            races: self.album.0.len(),
            votes: votes(&self.table, &self.players),
            columns: self.format.columns(),
            has_update: self.versions.update().is_some(),
            has_results: results::are_seen(
                self.results.as_deref(),
                shown,
                *self.format,
                &self.table,
            ),
            now,
        };
        let reply = shown.act(act, around);
        if self.table.is_drawn() && reply.order.is_some_and(Order::changes_the_race) {
            self.touched.write(Touched(Touch::Refused));
            return;
        }
        if let Some(touch) = reply.touch {
            self.touched.write(Touched(touch));
        }
        if let Some(order) = reply.order {
            self.obey(order, hands.controller());
        }
    }

    fn go(&mut self, entry: RoomRequest) {
        if let Some(server) = &self.server
            && let Err(e) = self.table.go(server, entry)
        {
            error!("the server cannot be used: {e}");
        }
    }

    fn copy_code(&mut self) {
        let (Standing::In(code), Some(clipboard)) = (self.table.standing(), &mut self.clipboard)
        else {
            return;
        };
        match clipboard.set_text(code.to_string()) {
            Ok(()) => self.copied.0 = Some(self.time.elapsed()),
            Err(e) => error!("the code cannot be copied: {e}"),
        }
    }

    fn pasted_code(&mut self) -> Option<RoomCode> {
        let text = self.clipboard.as_mut()?.fetch_text().poll_result()?;
        text.ok()?.parse().ok()
    }

    /// Does something with a race of the disk, unless the disk refuses.
    fn with_race<T>(
        &mut self,
        at: usize,
        what: impl FnOnce(&Races, &mut Souvenir) -> std::io::Result<T>,
    ) -> Option<T> {
        let (races, race) = (self.races.as_ref()?, self.album.0.get_mut(at)?);
        match what(races, race) {
            Ok(done) => Some(done),
            Err(e) => {
                error!("a race of the player cannot be used: {e}");
                self.touched.write(Touched(Touch::Refused));
                None
            }
        }
    }

    fn take(&mut self, chooser: usize, pick: Pick) {
        self.players.take(chooser, pick);
        if self.players.first_here() == Some(chooser) {
            let mine = pick.wished(self.settings.mine);
            if self.settings.mine != mine {
                self.settings.mine = mine;
            }
        }
    }

    /// Nothing moves any more once the next race is drawn.
    fn aim(&mut self, cup: usize) {
        if self.table.is_drawn() || cup == self.offer.chosen() {
            return;
        }
        self.offer.choose(cup);
        if self.table.decides() {
            self.table.choose(&self.offer.cup().id);
        }
    }

    fn obey(&mut self, order: Order, by: Controller) {
        match order {
            Order::Start(cup) => {
                self.aim(cup);
                if self.room() == Room::Refused {
                    self.table.go_home();
                }
                let choice = Some(self.offer.choice());
                if self.settings.last != choice {
                    self.settings.last = choice;
                }
                self.players.need_one(by, self.settings.mine);
                self.table.bring(self.players.players());
                self.table.refresh();
                let cup = &self.offer.cup().id;
                if !votes(&self.table, &self.players) {
                    self.table.start_on(cup);
                } else if let Some(player) = garage::player_of(&self.players, by) {
                    self.players.vote(player, cup);
                }
            }
            Order::Aim(cup) => self.aim(cup),
            Order::Abstain => {
                self.players.need_one(by, self.settings.mine);
                if let Some(player) = garage::player_of(&self.players, by) {
                    self.players.abstain(player);
                }
            }
            Order::PutAway => self.commands.remove_resource::<Results>(),
            Order::Karts(more) => {
                self.table.resize(more);
                self.table.refresh();
            }
            Order::Turn(row, by) => self.settings.turn(row, by, self.cards.all()),
            Order::Ready => {
                self.players.need_one(by, self.settings.mine);
                if let Some(player) = garage::player_of(&self.players, by) {
                    self.players.change_mind(player);
                }
            }
            Order::EnterGarage => {
                self.dressing.0 = None;
                self.players.need_one(by, self.settings.mine);
            }
            Order::Dress(player) => self.dressing.0 = self.players.controller(player),
            Order::Browse(rack, way) => {
                let chooser = garage::chooser(&self.players, by);
                let entrants = self.players.entrants(self.table.places());
                let now = entrants.get(chooser).map(|(_, now)| rack.pick_of(*now));
                if let Some(next) = now.and_then(|now| garage::beside(now, way, *self.format)) {
                    self.take(chooser, next);
                }
            }
            Order::Take(pick) => {
                let by = self.dressing.0.unwrap_or(by);
                let chooser = garage::chooser(&self.players, by);
                self.take(chooser, pick);
            }
            Order::Watch(at) => {
                let tape = self.with_race(at, |races, race| races.read(race));
                self.projector.0 = tape.map(Arc::new);
            }
            Order::Keep(at) => {
                self.with_race(at, |races, race| races.put(race, race.stay.other()));
            }
            Order::Create => {
                self.go(RoomRequest::Create);
                self.table.govern(self.settings.governance);
                self.table.deal(self.settings.items);
                self.table.choose(&self.offer.cup().id);
            }
            Order::Enter(code) => self.go(RoomRequest::Join { code }),
            Order::CopyCode => self.copy_code(),
            Order::LeaveRoom => self.table.go_home(),
            Order::Download => {
                if let Err(e) = open::that_detached(DOWNLOAD) {
                    error!("no browser opens {DOWNLOAD}: {e}");
                }
            }
            // The same way out as the button of the window.
            Order::Quit => {
                let closed = self.window.iter();
                self.closing
                    .write_batch(closed.map(|window| WindowCloseRequested { window }));
            }
        }
    }
}

/// Where this screen plays.
#[derive(SystemParam)]
struct Place<'w> {
    table: Res<'w, Table>,
    players: Res<'w, LocalPlayers>,
    server: Option<Res<'w, Server>>,
    offer: Res<'w, Offer>,
    album: Res<'w, Album>,
    results: Option<Res<'w, Results>>,
    format: Res<'w, Format>,
}

impl Place<'_> {
    fn shows_results(&self, front: &Front) -> bool {
        results::are_seen(self.results.as_deref(), front, *self.format, &self.table)
    }

    fn votes(&self) -> bool {
        votes(&self.table, &self.players)
    }

    fn room(&self) -> Room {
        room(&self.table, self.server.as_deref())
    }
}

fn offered(offer: &Offer) -> Offered {
    Offered {
        steps: offer.steps,
        modes: 1,
        cups: offer.cups().count(),
        cup: offer.chosen(),
    }
}

/// Whether a race has to be voted for. A room that does not answer yet is asked to start.
fn votes(table: &Table, players: &LocalPlayers) -> bool {
    table.view().is_some() && !table.decides_with(players.len())
}

fn room(table: &Table, server: Option<&Server>) -> Room {
    match (table.standing(), server) {
        (Standing::Home, None) => Room::Stranded,
        (Standing::Home, Some(_)) => Room::Home,
        (Standing::Refused(_), _) => Room::Refused,
        (Standing::Connecting | Standing::In(_), _) if table.is_led() => Room::Guest,
        (Standing::Connecting | Standing::In(_), _) => Room::Member,
    }
}

fn act(
    mut events: Events,
    time: Res<Time<Real>>,
    mut hands: ResMut<Hands>,
    mut front: ResMut<Front>,
    mut station: Station,
    phones: Option<Res<Phones>>,
    mut was_refused: Local<bool>,
) {
    let mut events = events.read(&mut hands);
    // What was pressed in the race that ends means nothing here.
    if station.screen.is_changed() {
        events.clear();
    }
    let now = time.elapsed();
    let mut shown = front.clone();
    for event in events {
        if let Some(act) = event.act(&mut hands, &shown, now) {
            station.answer(act, &mut shown, &hands, now);
        }
    }
    if let Some(act) = hands.again(&shown, now) {
        station.answer(act, &mut shown, &hands, now);
    }
    for (phone, ask) in phones.map_or_else(Vec::new, |phones| phones.0.take_asks()) {
        let act = hands.ask(phone, ask, &shown);
        station.answer(act, &mut shown, &hands, now);
    }
    if let Some(order) = shown.wait(now) {
        station.obey(order, hands.controller());
        shown = Front::default();
    }
    if shown == Front::Tiles(Tile::Ready) && !votes(&station.table, &station.players) {
        shown = Front::default();
    }
    // The tile that says why, and that goes back home.
    let is_refused = station.room() == Room::Refused;
    if is_refused
        && !std::mem::replace(&mut *was_refused, is_refused)
        && matches!(shown, Front::Tiles(_))
    {
        shown = Front::Tiles(Tile::Online(Entrance::Join));
    }
    *was_refused = is_refused;
    front.set_if_neq(shown);
}

/// What takes the place of the tiles. All of them are soon there, and one is seen.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
enum View {
    Tiles,
    Page(Page),
    /// A code, typed on a keyboard.
    Typing,
    /// A code, from a grid of letters.
    Grid,
    Leaving,
    Modes,
    /// Some of the cups.
    Cups(usize),
    Garage(Rack),
    /// Some of the races that are over.
    Races(usize),
}

impl View {
    /// The first one to build comes last.
    fn all(offered: Offered, races: usize) -> Vec<Self> {
        let leaves = offered.cups.div_ceil(LEAF);
        let steps = offered.seen().flat_map(|step| match step {
            Card::Mode(_) => vec![Self::Modes],
            Card::Cup(_) => (0..leaves).map(Self::Cups).collect(),
        });
        let others = [
            Self::Grid,
            Self::Typing,
            Self::Leaving,
            Self::Garage(Rack::Drivers),
            Self::Garage(Rack::Vehicles),
            Self::Page(Page::Sound),
            Self::Page(Page::Game),
            Self::Tiles,
        ];
        let races = (0..races.div_ceil(LEAF).max(1)).rev().map(Self::Races);
        steps.chain(races).chain(others).collect()
    }

    fn of(front: &Front, hand: Hand) -> Self {
        match (front, hand) {
            (Front::Tiles(_), _) => Self::Tiles,
            (Front::Settings(row), _) => Self::Page(Page::of(*row)),
            (Front::Choosing(card), _) => match card {
                Card::Mode(_) => Self::Modes,
                Card::Cup(_) => Self::Cups(card.leaf()),
            },
            (Front::Garage(rack), _) => Self::Garage(*rack),
            (Front::Races(at), _) => Self::Races(at / LEAF),
            (Front::Code(_), Hand::Gamepad(_) | Hand::Phone(_)) => Self::Grid,
            (Front::Code(_), Hand::Keyboard | Hand::Mouse) => Self::Typing,
            (Front::Leaving { .. }, _) => Self::Leaving,
        }
    }
}

fn shown(is_shown: bool) -> Visibility {
    if is_shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

fn raise(front: Res<Front>, hands: Res<Hands>, mut views: Query<(&View, &mut Visibility)>) {
    let now = View::of(&front, hands.hand);
    for (view, mut visibility) in &mut views {
        visibility.set_if_neq(shown(*view == now));
    }
}

fn lift(
    front: Res<Front>,
    hands: Res<Hands>,
    time: Res<Time<Real>>,
    mut cards: Query<(&mut Lift, &tiles::Leans, &mut UiTransform, &mut ZIndex)>,
) {
    for (mut lift, leans, mut place, mut order) in &mut cards {
        let is_chosen = leans.0.iter().any(|goal| front.is_on(*goal));
        let pace = match hands.hand {
            Hand::Mouse => Pace::Eased,
            Hand::Keyboard | Hand::Gamepad(_) | Hand::Phone(_) => Pace::AtOnce,
        };
        place.set_if_neq(lift.follow(is_chosen, pace, time.delta_secs()));
        order.set_if_neq(ZIndex(is_chosen.into()));
    }
}

fn mark(front: Res<Front>, mut marks: Query<(&Mark, &mut Visibility)>) {
    for (Mark(goal), mut visibility) in &mut marks {
        visibility.set_if_neq(shown(front.is_on(*goal)));
    }
}

fn open(mut commands: Commands) {
    let camera = (Camera2d, Msaa::Off, Direct);
    commands.spawn((DespawnOnExit(Screen::Lobby), IsDefaultUiCamera, camera));
}

/// Aims at the next race once it is known, and again if it changes. Players then look elsewhere if they
/// like, until it is drawn. The light tells first what it stops on.
fn follow(
    table: Res<Table>,
    draw: Res<Draw>,
    mut offer: ResMut<Offer>,
    mut last: Local<Option<(CupId, bool)>>,
) {
    let known = table.is_settled() && !draw.is_jumping();
    let known = known.then(|| (table.cup().clone(), table.is_drawn()));
    if *last != known {
        if let Some((cup, _)) = &known {
            offer.follow(cup);
        }
        *last = known;
    }
}

/// What the menu was written for.
#[derive(Component, PartialEq)]
struct Written {
    language: Language,
    theme: Theme,
    format: Format,
}

/// Holds the views, and knows those that are not there yet.
#[derive(Component)]
struct Zone(Vec<View>);

fn write(
    mut commands: Commands,
    bench: Workbench,
    offer: Res<Offer>,
    album: Res<Album>,
    format: Res<Format>,
    written: Query<(Entity, &Written)>,
) {
    let settings = &bench.settings;
    let now = Written {
        language: settings.language(),
        theme: settings.theme(),
        format: *format,
    };
    if written.iter().any(|(_, before)| *before == now) {
        return;
    }
    for (old, _) in &written {
        commands.entity(old).despawn();
    }
    let kit = bench.kit();
    let texts = settings.texts();
    let ground = BackgroundColor(kit.palette().ground);
    let zone = Node {
        left: vmin(5),
        right: vmin(43),
        top: vmin(16),
        bottom: vmin(15),
        ..cardboard::whole()
    };
    let title = Node {
        position_type: PositionType::Absolute,
        left: vmin(5),
        top: vmin(2.6),
        ..default()
    };
    let part = (
        DespawnOnExit(Screen::Lobby),
        now,
        cardboard::whole(),
        Sheet::Ground,
        ground,
    );
    let size = match *format {
        Format::Tall | Format::Square => 6.6,
        Format::Wide => 9.0,
    };
    commands.spawn(part).with_children(|menu| {
        menu.spawn((
            kit.text("Grand Petit Prix", size),
            TextLayout::no_wrap(),
            title,
        ));
        menu.spawn((Zone(View::all(offered(&offer), album.0.len())), zone));
        releases::spawn(menu);
        people::spawn(&kit, menu, texts);
        help::spawn(menu);
        kit.band(menu);
    });
}

/// Builds one view in each frame, so that none is long, and first the one that is asked for.
fn furnish(
    mut commands: Commands,
    bench: Workbench,
    (offer, album): (Res<Offer>, Res<Album>),
    front: Res<Front>,
    hands: Res<Hands>,
    format: Res<Format>,
    zone: Single<(Entity, &mut Zone)>,
) {
    let (entity, mut zone) = zone.into_inner();
    let missing = &mut zone.bypass_change_detection().0;
    let now = View::of(&front, hands.hand);
    let next = match missing.iter().position(|view| *view == now) {
        Some(at) => Some(missing.remove(at)),
        None => missing.pop(),
    };
    let Some(view) = next else { return };
    let kit = bench.kit();
    let language = bench.settings.language();
    let texts = language.texts();
    let place = Node {
        flex_direction: FlexDirection::Column,
        row_gap: vmin(2.4),
        ..cardboard::whole()
    };
    commands.entity(entity).with_children(|zone| {
        let mut place = zone.spawn((view, place, Visibility::Hidden));
        place.with_children(|place| match view {
            View::Tiles => tiles::spawn(&kit, place, *format, &offer, language),
            View::Page(page) => menu::sheet(&kit, place, page, *format, texts),
            View::Typing => code::typing(&kit, place, *format, texts),
            View::Grid => code::grid(&kit, place, *format, texts),
            View::Garage(rack) => garage::spawn(&kit, place, *format, rack, &texts.lobby),
            View::Races(leaf) => {
                album::spawn(&kit, place, *format, (&album, leaf), &offer, language)
            }
            View::Leaving => leave::spawn(&kit, place, *format, texts),
            View::Modes => steps::modes(&kit, place, *format, &texts.lobby),
            View::Cups(leaf) => steps::cups(&kit, place, *format, &offer, leaf, language),
        });
    });
}
