//! What is seen through the tiles: a picture of the race behind the menu, then that race itself once
//! a tile has been chosen for a moment.

use std::time::Duration;

use bevy::camera::{RenderTarget, Viewport};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::ui::UiGlobalTransform;
use bevy::window::PrimaryWindow;

use director::Shot;
use sim::{Body, GridSize, KartId};

use super::curtain;
use super::demo::{Demo, Running, Seeds};
use super::{Build, Entrance, Front, Tile, shown};
use crate::Screen;
use crate::cardboard::{self, Sheet};
use crate::cutout::{Cut, Cutout, Faded};
use crate::direct::Direct;
use crate::engine::Pictures;
use crate::pace::Attention;
use crate::race::Follow;
use crate::scenery::showroom::Visitor;
use crate::set::Stage;
use crate::settings::{Focus, Previews, Settings};
use crate::views::{Arrange, Chase, lens};

/// While the picture of a tile gives way to its race, which already plays.
const FADE: Duration = Duration::from_millis(250);
/// Pictures drawn in a row with nothing missing, before one is kept.
const POSES: u32 = 3;
/// Around a card, for its shadow.
const MARGIN: f32 = 8.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Preview>()
        .init_resource::<Stills>()
        .init_resource::<Demo>()
        .init_resource::<Opening>()
        .init_resource::<Seeds>()
        .add_systems(
            Update,
            (ask, pose, choose, film, prepare, hang, cut, curtain::open)
                .chain()
                .after(Build)
                .after(Follow)
                .before(Arrange)
                .run_if(in_state(Screen::Lobby))
                .run_if(resource_exists::<Stage>)
                .run_if(resource_exists::<Assets<Cutout>>),
        )
        .add_systems(FixedUpdate, play.run_if(in_state(Screen::Lobby)))
        .add_systems(OnExit(Screen::Lobby), close);
}

/// A hole through which the race is seen, on this tile.
#[derive(Component)]
pub(super) struct Shows(pub(super) Tile);

/// The picture of the race. It is stretched when the window changes, until there is a new one.
#[derive(Component)]
struct Picture;

/// Lies on a sheet and takes its place while there is a hole in it.
#[derive(Component)]
struct Paper;

/// What is seen through a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Subject {
    Race,
    Engine,
}

impl Subject {
    fn of(tile: Tile) -> Self {
        match tile {
            Tile::Play | Tile::Garage | Tile::Races | Tile::Online(_) | Tile::Update => Self::Race,
            Tile::Settings => Self::Engine,
        }
    }
}

/// Films what the tile that plays shows.
#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) enum Onlooker {
    Race(Shot),
    Engine,
}

/// Poses for the picture of a tile.
#[derive(Component)]
struct Photographer(Subject);

#[derive(Clone, Copy, Debug, Default, PartialEq, Resource)]
pub(crate) enum Preview {
    #[default]
    Still,
    Playing {
        tile: Tile,
        since: Duration,
    },
}

impl Preview {
    fn next(self, chosen: Option<Tile>, is_ready: bool, now: Duration) -> Self {
        match (self, chosen) {
            (Self::Playing { tile, .. }, Some(chosen)) if tile == chosen && is_ready => self,
            (_, Some(tile)) if is_ready => Self::Playing { tile, since: now },
            _ => Self::Still,
        }
    }

    fn tile(self) -> Option<Tile> {
        match self {
            Self::Playing { tile, .. } => Some(tile),
            Self::Still => None,
        }
    }

    /// How much of the picture of a tile is still seen over its race, from 1 to 0.
    fn cover(self, over: Tile, now: Duration) -> f32 {
        match self {
            Self::Playing { tile, .. } if tile == over => {
                let done = self.age(now).div_duration_f32(FADE).min(1.0);
                1.0 - done * done * (3.0 - 2.0 * done)
            }
            _ => 1.0,
        }
    }

    pub(crate) fn subject(self) -> Option<Subject> {
        self.tile().map(Subject::of)
    }

    pub(crate) fn age(self, now: Duration) -> Duration {
        match self {
            Self::Playing { since, .. } => now.saturating_sub(since),
            Self::Still => Duration::ZERO,
        }
    }
}

/// Two equal scenes give the same pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Scene {
    set: Entity,
    window: UVec2,
}

#[derive(Default, Resource)]
pub(crate) enum Stills {
    #[default]
    Missing,
    Posing {
        scene: Scene,
        pictures: Vec<(Tile, Handle<Faded>)>,
        /// The subjects take turns, as one kart is not the same for both.
        subject: Subject,
        complete: u32,
    },
    Taken {
        scene: Scene,
        pictures: Vec<(Tile, Handle<Faded>)>,
    },
}

impl Stills {
    fn scene(&self) -> Option<Scene> {
        match self {
            Self::Missing => None,
            Self::Posing { scene, .. } | Self::Taken { scene, .. } => Some(*scene),
        }
    }

    pub(crate) fn subject(&self) -> Option<Subject> {
        match self {
            Self::Posing { subject, .. } => Some(*subject),
            Self::Missing | Self::Taken { .. } => None,
        }
    }

    pub(crate) fn are_taken(&self) -> bool {
        matches!(self, Self::Taken { .. })
    }

    fn of(&self, tile: Tile) -> Option<&Handle<Faded>> {
        let Self::Taken { pictures, .. } = self else {
            return None;
        };
        let found = pictures.iter().find(|(shown, _)| *shown == tile);
        found.map(|(_, picture)| picture)
    }
}

fn close(mut preview: ResMut<Preview>, mut stills: ResMut<Stills>) {
    *preview = Preview::Still;
    if stills.subject().is_some() {
        *stills = Stills::Missing;
    }
}

fn ask(stage: Res<Stage>, mut demo: ResMut<Demo>, mut seeds: ResMut<Seeds>) {
    if let Some((_, track)) = stage.ready() {
        demo.ask(track, &mut seeds);
    }
}

fn play(preview: Res<Preview>, mut demo: ResMut<Demo>, mut seeds: ResMut<Seeds>) {
    if preview.subject() == Some(Subject::Race)
        && let Some(running) = demo.running_mut()
    {
        running.step(&mut seeds);
    }
}

/// Each tile shows another kart of the same race. The first one shows how its race begins, so that
/// nothing jumps when it does.
fn posing(running: &Running, tile: Tile) -> Option<Eye> {
    let shot = running.shot();
    let ahead = match tile {
        Tile::Play | Tile::Garage | Tile::Races | Tile::Update => 0,
        Tile::Online(Entrance::Create) => 3,
        Tile::Online(Entrance::Join) => 6,
        Tile::Settings => return Some(Eye::Engine),
    };
    let grid = GridSize::FULL;
    let kart = grid.kart((shot.kart.index() + ahead) % grid.get())?;
    let body = body_of(running, kart)?;
    Some(Eye::Race(if ahead == 0 {
        Chase::from(shot.view, kart, &body)
    } else {
        Chase::behind(kart, &body)
    }))
}

/// What moves a camera.
#[derive(Debug, PartialEq)]
enum Eye {
    Race(Chase),
    Engine,
}

impl Eye {
    fn hold(self, camera: &mut EntityCommands) {
        match self {
            Self::Race(chase) => camera.insert(chase),
            Self::Engine => camera.insert(Visitor),
        };
    }
}

fn body_of(running: &Running, kart: KartId) -> Option<Body> {
    let bodies = running.between(1.0);
    let found = bodies.into_iter().find(|(id, ..)| *id == kart);
    found.map(|(.., body)| body)
}

fn pose(
    mut commands: Commands,
    (stage, demo, pictures): (Res<Stage>, Res<Demo>, Option<Res<Pictures>>),
    window: Single<&Window, With<PrimaryWindow>>,
    holes: Query<(&Shows, &ComputedNode)>,
    mut cameras: Query<(Entity, &Photographer, &mut Camera)>,
    mut stills: ResMut<Stills>,
    (mut images, mut faded): (ResMut<Assets<Image>>, ResMut<Assets<Faded>>),
) {
    let scene = stage.ready().map(|(set, _)| Scene {
        set,
        window: window.physical_size(),
    });
    if stills.scene().is_some() && stills.scene() != scene {
        cameras
            .iter()
            .for_each(|(camera, ..)| commands.entity(camera).despawn());
        *stills = Stills::Missing;
    }
    let are_complete = pictures.is_none_or(|pictures| pictures.are_complete());
    *stills = match std::mem::take(&mut *stills) {
        Stills::Missing => {
            let (Some(scene), Some(running)) = (scene, demo.running()) else {
                return;
            };
            let mut taken = Vec::new();
            for (Shows(tile), node) in &holes {
                let size = node.size().as_uvec2();
                let eye = posing(running, *tile).filter(|_| size.min_element() > 0);
                let Some(eye) = eye else { continue };
                // The format of most windows. Another one only takes longer.
                let format = TextureFormat::Bgra8UnormSrgb;
                let picture = images.add(Image::new_target_texture(size.x, size.y, format, None));
                let subject = Subject::of(*tile);
                eye.hold(&mut commands.spawn((
                    DespawnOnExit(Screen::Lobby),
                    Photographer(subject),
                    Direct,
                    lens(),
                    RenderTarget::from(picture.clone()),
                    Camera {
                        order: -2,
                        is_active: subject == Subject::Race,
                        ..default()
                    },
                )));
                taken.push((
                    *tile,
                    faded.add(Faded {
                        picture,
                        cover: 1.0,
                    }),
                ));
            }
            if taken.is_empty() {
                return;
            }
            Stills::Posing {
                scene,
                pictures: taken,
                subject: Subject::Race,
                complete: 0,
            }
        }
        Stills::Posing {
            scene,
            pictures,
            subject,
            complete,
        } => {
            let complete = if are_complete { complete + 1 } else { 0 };
            if complete < POSES {
                Stills::Posing {
                    scene,
                    pictures,
                    subject,
                    complete,
                }
            } else if subject == Subject::Race {
                for (_, photographer, mut camera) in &mut cameras {
                    camera.is_active = photographer.0 == Subject::Engine;
                }
                Stills::Posing {
                    scene,
                    pictures,
                    subject: Subject::Engine,
                    complete: 0,
                }
            } else {
                cameras
                    .iter()
                    .for_each(|(camera, ..)| commands.entity(camera).despawn());
                Stills::Taken { scene, pictures }
            }
        }
        taken => taken,
    };
}

fn choose(
    (front, settings, time): (Res<Front>, Res<Settings>, Res<Time<Real>>),
    attention: Attention,
    stills: Res<Stills>,
    holes: Query<(&Shows, &InheritedVisibility)>,
    mut demo: ResMut<Demo>,
    mut preview: ResMut<Preview>,
) {
    let is_seen = |tile: &Tile| {
        let mut holes = holes.iter();
        holes.any(|(shows, seen)| shows.0 == *tile && seen.get())
    };
    let previews = match attention.focus() {
        Focus::Here => settings.previews,
        // Few frames are drawn there, and a race would jerk.
        Focus::Elsewhere => Previews::Still,
    };
    let chosen = match (&*front, previews) {
        // Their buttons lie on the race.
        (Front::Tiles(Tile::Garage | Tile::Races), Previews::Moving) => {
            Some(Tile::Play).filter(is_seen)
        }
        (Front::Tiles(tile), Previews::Moving) => Some(*tile).filter(is_seen),
        _ => None,
    };
    let is_ready = stills.are_taken() && demo.running().is_some();
    let next = preview.next(chosen, is_ready, time.elapsed());
    if next.tile() != preview.tile()
        && next.subject() == Some(Subject::Race)
        && let Some(running) = demo.running_mut()
    {
        running.cut();
    }
    preview.set_if_neq(next);
}

/// The hole through which a race plays, and the part of the window it is drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Resource)]
struct Opening(Option<(Entity, URect)>);

impl Opening {
    fn is_through(self, hole: Entity) -> bool {
        self.0.is_some_and(|(open, _)| open == hole)
    }
}

/// The part of the window that a hole reaches, which is larger than the hole when it leans.
fn around(node: &ComputedNode, at: &UiGlobalTransform, window: UVec2) -> URect {
    let half = 0.5 * node.size();
    let axes = at.matrix2;
    let half = axes.x_axis.abs() * half.x + axes.y_axis.abs() * half.y;
    let window = window.as_vec2();
    let min = (at.translation - half).floor().clamp(Vec2::ZERO, window);
    let max = (at.translation + half).ceil().clamp(Vec2::ZERO, window);
    URect::from_corners(min.as_uvec2(), max.as_uvec2())
}

fn film(
    mut commands: Commands,
    (preview, demo): (Res<Preview>, Res<Demo>),
    window: Single<&Window, With<PrimaryWindow>>,
    holes: Query<(Entity, &Shows, &ComputedNode, &UiGlobalTransform)>,
    mut camera: Query<(Entity, &mut Onlooker, &mut Camera)>,
    mut opening: ResMut<Opening>,
) {
    let found = preview.tile().and_then(|tile| {
        let (hole, _, node, at) = holes.iter().find(|(_, shows, ..)| shows.0 == tile)?;
        let place = around(node, at, window.physical_size());
        (!place.is_empty()).then_some((hole, place))
    });
    opening.set_if_neq(Opening(found));
    let (Some((_, place)), Some(running)) = (found, demo.running()) else {
        camera
            .iter()
            .for_each(|(camera, ..)| commands.entity(camera).despawn());
        return;
    };
    let viewport = Viewport {
        physical_position: place.min,
        physical_size: place.size(),
        ..default()
    };
    let (wanted, eye) = match preview.subject() {
        Some(Subject::Race) => {
            let shot = running.shot();
            let Some(body) = body_of(running, shot.kart) else {
                return;
            };
            let chase = Chase::from(shot.view, shot.kart, &body);
            (Onlooker::Race(shot), Eye::Race(chase))
        }
        Some(Subject::Engine) => (Onlooker::Engine, Eye::Engine),
        None => return,
    };
    if let Ok((id, mut onlooker, mut camera)) = camera.single_mut() {
        if *onlooker != wanted {
            *onlooker = wanted;
            eye.hold(commands.entity(id).remove::<(Chase, Visitor)>());
        }
        if camera.physical_viewport_rect() != Some(place) {
            camera.viewport = Some(viewport);
        }
        return;
    }
    eye.hold(&mut commands.spawn((
        DespawnOnExit(Screen::Lobby),
        wanted,
        Direct,
        lens(),
        Camera {
            order: -1,
            viewport: Some(viewport),
            ..default()
        },
    )));
}

/// Puts a picture in each new hole, below a curtain if it is not taken yet, and a paper on each
/// sheet that has one.
fn prepare(
    mut commands: Commands,
    stills: Res<Stills>,
    holes: Query<(Entity, &Shows), Added<Shows>>,
    parents: Query<&ChildOf>,
    sheets: Query<&Sheet>,
    mut cutouts: ResMut<Assets<Cutout>>,
) {
    let mut covered = Vec::new();
    for (hole, Shows(tile)) in &holes {
        let picture = Node {
            border_radius: BorderRadius::all(vmin(0.8)),
            ..cardboard::whole()
        };
        let picture = (
            Picture,
            picture,
            MaterialNode::<Faded>::default(),
            Visibility::Hidden,
        );
        commands.entity(hole).with_children(|hole| {
            hole.spawn((picture, ZIndex(-2)));
            if !stills.are_taken() {
                curtain::close(hole, *tile);
            }
        });
        for above in parents.iter_ancestors(hole) {
            let Ok(sheet) = sheets.get(above) else {
                continue;
            };
            if covered.contains(&above) {
                continue;
            }
            covered.push(above);
            let margin = match sheet {
                Sheet::Ground => vmin(0),
                Sheet::Card => vmin(-MARGIN),
            };
            let node = Node {
                left: margin,
                right: margin,
                top: margin,
                bottom: margin,
                ..cardboard::whole()
            };
            let blank = cutouts.add(Cutout {
                cut: Cut::default(),
            });
            let paper = (Paper, node, MaterialNode(blank), Visibility::Hidden);
            let paper = commands.spawn(paper).id();
            commands.entity(above).insert_children(0, &[paper]);
        }
    }
}

fn hang(
    (stills, opening, settings): (Res<Stills>, Res<Opening>, Res<Settings>),
    (preview, time): (Res<Preview>, Res<Time<Real>>),
    mut faded: ResMut<Assets<Faded>>,
    mut holes: Query<(Entity, &Shows, &Children, &mut BackgroundColor)>,
    mut pictures: Query<(&mut MaterialNode<Faded>, &mut Visibility), With<Picture>>,
) {
    for (hole, Shows(tile), inside, mut bottom) in &mut holes {
        let is_open = opening.is_through(hole);
        bottom.set_if_neq(BackgroundColor(if is_open {
            Color::NONE
        } else {
            settings.theme().palette().cut
        }));
        let mut pictures = pictures.iter_many_mut(inside);
        while let Some(found) = pictures.fetch_next() {
            let Ok((mut picture, mut visibility)) = found else {
                continue;
            };
            if let Some(still) = stills.of(*tile) {
                picture.set_if_neq(MaterialNode(still.clone()));
            }
            let cover = preview.cover(*tile, time.elapsed());
            let hung = faded.get(&picture.0).map(|faded| faded.cover);
            if hung.is_some_and(|hung| hung != cover)
                && let Some(mut faded) = faded.get_mut(&picture.0)
            {
                faded.cover = cover;
            }
            visibility.set_if_neq(shown(hung.is_some() && (!is_open || cover > 0.0)));
        }
    }
}

/// Opens the papers over the race. They are drawn once whole while the pictures are taken, so that
/// their pipeline is there when a hole opens.
fn cut(
    (stills, opening, settings): (Res<Stills>, Res<Opening>, Res<Settings>),
    window: Single<&Window, With<PrimaryWindow>>,
    parents: Query<&ChildOf>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut sheets: Query<(&Sheet, &mut BackgroundColor, Option<&mut BoxShadow>)>,
    mut papers: Query<(Entity, &ChildOf, &MaterialNode<Cutout>, &mut Visibility), With<Paper>>,
    mut cutouts: ResMut<Assets<Cutout>>,
) {
    let palette = settings.theme().palette();
    let unit = window.physical_size().min_element() as f32 / 100.0;
    for (paper, sheet, cutout, mut visibility) in &mut papers {
        let (Ok((node, at)), Ok((below, _))) = (nodes.get(paper), nodes.get(sheet.0)) else {
            continue;
        };
        let Ok((kind, mut ground, shadow)) = sheets.get_mut(sheet.0) else {
            continue;
        };
        let open = opening
            .0
            .filter(|(hole, _)| parents.iter_ancestors(*hole).any(|above| above == sheet.0));
        visibility.set_if_neq(shown(open.is_some() || stills.subject().is_some()));
        let (color, dark) = kind.colors(palette);
        let is_seen = |color| if open.is_some() { Color::NONE } else { color };
        ground.set_if_neq(BackgroundColor(is_seen(color)));
        if let Some(mut shadow) = shadow
            && shadow.0.iter().any(|style| style.color != is_seen(dark))
        {
            for style in &mut shadow.0 {
                style.color = is_seen(dark);
            }
        }
        let middle = 0.5 * node.size();
        let hole = open.and_then(|(hole, place)| match kind {
            Sheet::Ground => Some(place.as_rect()),
            Sheet::Card => {
                let (node, hole) = nodes.get(hole).ok()?;
                let from = at.affine().inverse().transform_point2(hole.translation);
                Some(Rect::from_center_size(middle + from, node.size()))
            }
        });
        let place = Rect::from_center_size(middle, below.size());
        let wanted = Cut::new(*kind, palette, unit, place, hole);
        let is_known = cutouts.get(cutout).is_some_and(|known| known.cut == wanted);
        if !is_known && let Some(mut cutout) = cutouts.get_mut(cutout) {
            cutout.cut = wanted;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(in crate::lobby) mod tests {
    use std::time::Instant;

    use bevy::math::Affine2;
    use bevy::time::TimeUpdateStrategy;

    use super::super::demo::tests::{HOUSE, asked};
    use super::*;
    use crate::choice::Steps;
    use crate::choice::tests::offer_of;
    use crate::direct::tests::{develop, snap, studio_of};
    use crate::matter::Grains;
    use crate::scenery::showroom::poses;
    use crate::set::tests::pipelines;
    use crate::settings::Theme;
    use crate::sunlight::tests::smooth;
    use crate::texts::Language;
    use crate::{engine, lobby, menu, race, views};

    pub(in crate::lobby) const SIZE: UVec2 = UVec2::new(640, 360);
    const LIMIT: Duration = Duration::from_secs(180);
    const FRAME: Duration = Duration::from_millis(50);
    const LONG: Duration = Duration::from_secs(1);

    /// The menu once its curtains are open, while time stands still.
    pub(in crate::lobby) fn menu_of(theme: Theme, settings: impl FnOnce(&mut Settings)) -> App {
        let mut app = curtained(theme, settings);
        let world = app.world_mut();
        let curtains = world.query_filtered::<Entity, With<curtain::Curtain>>();
        let curtains: Vec<_> = { curtains }.iter(world).collect();
        curtains.into_iter().for_each(|curtain| {
            world.despawn(curtain);
        });
        app
    }

    fn curtains(app: &mut App) -> usize {
        let world = app.world_mut();
        world.query::<&curtain::Curtain>().iter(world).count()
    }

    fn pictures(app: &mut App) -> Vec<Visibility> {
        let world = app.world_mut();
        let mut shown = world.query_filtered::<&Visibility, With<Picture>>();
        shown.iter(world).copied().collect()
    }

    /// The menu as soon as its pictures are taken.
    fn curtained(theme: Theme, settings: impl FnOnce(&mut Settings)) -> App {
        let mut app = begun(theme, settings);
        update_until(&mut app, Stills::are_taken);
        app
    }

    fn update_until(app: &mut App, is_done: fn(&Stills) -> bool) -> u32 {
        let start = Instant::now();
        let mut frames = 0;
        while !is_done(app.world().resource::<Stills>()) {
            assert!(start.elapsed() < LIMIT, "no picture is taken");
            app.update();
            frames += 1;
        }
        frames
    }

    fn begun(theme: Theme, settings: impl FnOnce(&mut Settings)) -> App {
        let mut app = studio_of(SIZE, engine::plugins());
        let mut chosen = Settings::in_language(Language::French).in_theme(theme);
        settings(&mut chosen);
        app.init_state::<Screen>()
            .insert_resource(offer_of(1, Steps::OnlyChoices))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
            .insert_resource(chosen)
            .insert_resource(Seeds(3))
            .insert_resource(crate::table::Server("http://127.0.0.1:9".into()))
            .add_plugins((race::plugin, views::plugin, lobby::plugin, menu::plugin));
        app.finish();
        app.cleanup();
        let world = app.world_mut();
        let grains = world.resource_mut::<Assets<Image>>().add(smooth());
        world.insert_resource(Grains::done(grains));
        app
    }

    fn go(app: &mut App, screen: Screen) {
        let mut next = app.world_mut().resource_mut::<NextState<Screen>>();
        next.set(screen);
        app.update();
    }

    pub(in crate::lobby) fn pass(app: &mut App, time: Duration) {
        // The most that Bevy lets pass in a frame.
        let frame = if time < LONG { FRAME } else { LONG / 4 };
        app.insert_resource(TimeUpdateStrategy::ManualDuration(frame));
        for _ in 0..time.as_millis().div_ceil(frame.as_millis()) {
            app.update();
        }
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        app.update();
    }

    fn choose_tile(app: &mut App, tile: Tile) {
        *app.world_mut().resource_mut::<Front>() = Front::Tiles(tile);
    }

    /// Where the hole of a tile is, without its edges.
    fn hole(app: &mut App, tile: Tile) -> URect {
        let world = app.world_mut();
        let mut holes = world.query::<(&Shows, &ComputedNode, &UiGlobalTransform)>();
        let mut holes = holes.iter(world);
        let (_, node, at) = holes.find(|(shows, ..)| shows.0 == tile).unwrap();
        around(node, at, SIZE)
    }

    /// The graphics card of the macOS runners draws no kart, and leaves stray pixels.
    const IS_VIRTUAL: bool = cfg!(target_os = "macos");
    /// The part of two equal pictures that may differ.
    pub(in crate::lobby) const STRAY: f32 = if IS_VIRTUAL { 1e-3 } else { 0.0 };

    /// The share of these pixels that differ by more than a shade.
    pub(in crate::lobby) fn changed(
        before: &[u8],
        after: &[u8],
        place: impl Fn(UVec2) -> bool,
    ) -> f32 {
        let (mut seen, mut changed) = (0, 0);
        for (n, (before, after)) in before.chunks(4).zip(after.chunks(4)).enumerate() {
            let at = UVec2::new(n as u32 % SIZE.x, n as u32 / SIZE.x);
            if place(at) {
                seen += 1;
                let away = |(a, b): (&u8, &u8)| a.abs_diff(*b) > 6;
                changed += u32::from(before.iter().zip(after).any(away));
            }
        }
        changed as f32 / seen as f32
    }

    #[test]
    fn a_leaning_hole_is_filmed_whole() {
        let node = ComputedNode {
            size: vec2(200.0, 100.0),
            ..default()
        };
        let part = |degrees: f32, at: Vec2| {
            let turn = Affine2::from_angle_translation(degrees.to_radians(), at);
            let URect { min, max } = around(&node, &turn.into(), uvec2(1280, 720));
            [min.x, min.y, max.x, max.y]
        };
        assert_eq!(part(0.0, vec2(300.0, 200.0)), [200, 150, 400, 250]);
        // 100 cos 30° + 50 sin 30° is 111.6, and 100 sin 30° + 50 cos 30° is 93.3.
        assert_eq!(part(30.0, vec2(300.0, 200.0)), [188, 106, 412, 294]);
        assert_eq!(part(0.0, vec2(50.0, 700.0)), [0, 650, 150, 720]);
    }

    #[test]
    fn each_tile_shows_another_kart_of_the_race() {
        let mut demo = asked(HOUSE);
        let running = demo.running_mut().unwrap();
        for _ in 0..600 {
            running.step(&mut Seeds(5));
        }
        let shot = running.shot();
        let bodies = running.between(1.0);
        let ahead = |by| {
            let (kart, _, body) = &bodies[(shot.kart.index() + by) % bodies.len()];
            (*kart, body)
        };
        let (kart, body) = ahead(0);
        let first = Some(Eye::Race(Chase::from(shot.view, kart, body)));
        assert_eq!(posing(running, Tile::Play), first);
        for (entrance, by) in [(Entrance::Create, 3), (Entrance::Join, 6)] {
            let (kart, body) = ahead(by);
            let seen = Some(Eye::Race(Chase::behind(kart, body)));
            assert_eq!(posing(running, Tile::Online(entrance)), seen);
        }
        assert_eq!(posing(running, Tile::Settings), Some(Eye::Engine));
    }

    /// Of the cameras of a kind, which draw before the interface when it is negative.
    fn orders<C: Component>(app: &mut App) -> Vec<isize> {
        let world = app.world_mut();
        let mut cameras = world.query_filtered::<&Camera, With<C>>();
        cameras.iter(world).map(|camera| camera.order).collect()
    }

    /// What the cameras that are on take a picture of.
    fn posers(app: &mut App) -> Vec<Subject> {
        let world = app.world_mut();
        let mut cameras = world.query::<(&Camera, &Photographer)>();
        let on = cameras.iter(world).filter(|(camera, _)| camera.is_active);
        on.map(|(_, photographer)| photographer.0).collect()
    }

    #[test]
    fn pictures_are_kept_once_nothing_is_missing() {
        let mut app = begun(Theme::Light, |_| {});
        update_until(&mut app, |stills| stills.subject().is_some());
        app.update();
        assert!(
            app.world().resource::<Preview>().tile().is_none(),
            "it does not wait for its picture"
        );
        assert_eq!(orders::<Photographer>(&mut app), [-2; 4]);
        assert_eq!(posers(&mut app), [Subject::Race; 3]);
        assert_eq!(pictures(&mut app), [Visibility::Hidden; 4]);
        let world = app.world_mut();
        let mut papers = world.query_filtered::<&Visibility, With<Paper>>();
        assert!(papers.iter(world).all(|shown| *shown != Visibility::Hidden));
        let is_next = |stills: &Stills| stills.subject() == Some(Subject::Engine);
        assert!(update_until(&mut app, is_next) >= POSES - 1);
        assert_eq!(posers(&mut app), [Subject::Engine]);
        assert!(update_until(&mut app, Stills::are_taken) >= POSES);
        app.update();
        assert_eq!(orders::<Photographer>(&mut app), [0; 0]);

        let mut app = begun(Theme::Light, |_| {});
        update_until(&mut app, |stills| stills.subject().is_some());
        go(&mut app, Screen::Race);
        assert!(matches!(app.world().resource::<Stills>(), Stills::Missing));
    }

    /// The race is filmed for this hole and no other one.
    fn check_filmed(app: &mut App, tile: Tile) {
        let place = hole(app, tile);
        assert_eq!(orders::<Onlooker>(app), [-1]);
        let shot = app.world().resource::<Demo>().running().unwrap().shot();
        let world = app.world_mut();
        let mut cameras = world.query::<(&Camera, &Onlooker)>();
        let (camera, onlooker) = cameras.single(world).unwrap();
        assert_eq!(camera.physical_viewport_rect(), Some(place));
        assert!(*onlooker == Onlooker::Race(shot));
        let mut holes = world.query::<(&Shows, &BackgroundColor)>();
        let open = holes
            .iter(world)
            .filter(|(_, color)| color.0 == Color::NONE);
        assert_eq!(open.map(|(shows, _)| shows.0).collect::<Vec<_>>(), [tile]);
    }

    #[test]
    fn a_hole_opens_only_in_the_sheets_below_it() {
        let mut app = menu_of(Theme::Light, |_| {});
        let start = Instant::now();
        while orders::<Onlooker>(&mut app).is_empty() {
            assert!(start.elapsed() < LIMIT, "no race plays");
            app.update();
        }
        check_filmed(&mut app, Tile::Play);

        let unit = SIZE.y as f32 / 100.0;
        let world = app.world_mut();
        let mut rounded = world.query_filtered::<&ComputedNode, With<Picture>>();
        for picture in rounded.iter(world) {
            let corners = <[[f32; 4]; 2]>::from(picture.border_radius);
            assert!(
                corners
                    .as_flattened()
                    .iter()
                    .all(|round| (round - 0.8 * unit).abs() < 1e-3),
                "{corners:?}"
            );
        }

        let mut holes = world.query::<(Entity, &Shows)>();
        let (hole, _) = holes
            .iter(world)
            .find(|(_, shows)| shows.0 == Tile::Play)
            .unwrap();
        let mut parents = world.query::<&ChildOf>();
        let below: Vec<_> = parents.query(world).iter_ancestors(hole).collect();
        let mut papers = world.query::<(&ChildOf, &Visibility, &MaterialNode<Cutout>)>();
        let cutouts = world.resource::<Assets<Cutout>>();
        for (sheet, shown, cutout) in papers.iter(world) {
            let is_cut = *shown != Visibility::Hidden;
            assert_eq!(is_cut, below.contains(&sheet.0));
            let Some(shadow) = world.get::<BoxShadow>(sheet.0) else {
                continue;
            };
            let (Val::VMin(down), Val::VMin(blur)) = (shadow[0].y_offset, shadow[0].blur_radius)
            else {
                panic!("{shadow:?}");
            };
            let fall = vec2(down, blur) * unit;
            let cut = cutouts.get(cutout).unwrap().cut;
            let sheet = world.get::<ComputedNode>(sheet.0).unwrap();
            let radii = vec2(sheet.border_radius.top_left.x, 0.8 * unit);
            assert!(
                cut.radii.abs_diff_eq(radii, 1e-3),
                "its corners change when it is cut"
            );
            assert!(
                cut.fall.abs_diff_eq(fall, 1e-3),
                "the shadow of a card moves when it is cut"
            );
        }
    }

    #[test]
    fn the_camera_goes_from_tile_to_tile() {
        let mut app = menu_of(Theme::Light, |_| {});
        let shot = |app: &App| app.world().resource::<Demo>().running().unwrap().shot();
        pass(&mut app, Duration::from_millis(100));
        let covers = |app: &mut App| {
            let world = app.world_mut();
            let mut hung = world.query_filtered::<&MaterialNode<Faded>, With<Picture>>();
            let faded = world.resource::<Assets<Faded>>();
            let hung = hung
                .iter(world)
                .map(|hung| faded.get(&hung.0).unwrap().cover);
            hung.filter(|cover| *cover < 1.0).collect::<Vec<_>>()
        };
        let fading = covers(&mut app);
        assert!(matches!(fading[..], [cover] if cover > 0.0), "{fading:?}");
        check_filmed(&mut app, Tile::Play);
        let first = shot(&app);
        pass(&mut app, Duration::from_millis(300));
        assert_eq!(shot(&app), first, "it cuts for nothing");
        let hidden = pictures(&mut app).into_iter();
        let hidden = hidden.filter(|shown| *shown == Visibility::Hidden);
        assert_eq!(hidden.count(), 1, "a picture stays over its race");

        let join = Tile::Online(Entrance::Join);
        choose_tile(&mut app, join);
        app.update();
        app.update();
        check_filmed(&mut app, join);
        let next = shot(&app);
        assert_ne!((next.kart, next.view), (first.kart, first.view));
    }

    #[test]
    fn a_tile_plays_at_once_when_its_race_is_there() {
        let at = Duration::from_millis;
        let join = Tile::Online(Entrance::Join);
        let playing = |tile, since| Preview::Playing {
            tile,
            since: at(since),
        };
        for (before, chosen, is_ready, after) in [
            (Preview::Still, Some(join), true, playing(join, 900)),
            (Preview::Still, Some(join), false, Preview::Still),
            (playing(join, 100), Some(join), true, playing(join, 100)),
            (playing(join, 100), Some(join), false, Preview::Still),
            (
                playing(join, 100),
                Some(Tile::Play),
                true,
                playing(Tile::Play, 900),
            ),
            (playing(join, 100), None, true, Preview::Still),
        ] {
            let what = format!("{before:?} with {chosen:?}");
            assert_eq!(before.next(chosen, is_ready, at(900)), after, "{what}");
        }
    }

    #[test]
    fn the_picture_of_a_tile_fades_over_its_race() {
        let at = Duration::from_millis;
        let preview = Preview::Playing {
            tile: Tile::Play,
            since: at(1000),
        };
        let cover = |now| preview.cover(Tile::Play, at(now));
        assert_eq!([1000, 1125, 1250, 9000].map(cover), [1.0, 0.5, 0.0, 0.0]);
        assert!(cover(1050) > 0.85 && cover(1200) < 0.15);
        assert_eq!(preview.cover(Tile::Settings, at(9000)), 1.0);
        assert_eq!(Preview::Still.cover(Tile::Play, at(9000)), 1.0);
    }

    fn check_one_hole_opens(theme: Theme) {
        let mut app = menu_of(theme, |settings| settings.previews = Previews::Still);
        let whole = develop(&mut app).pixels;
        app.world_mut().resource_mut::<Settings>().previews = Previews::Moving;
        app.update();
        let still = develop(&mut app).pixels;
        let play = hole(&mut app, Tile::Play);
        let share = changed(&whole, &still, |_| true);
        assert!(share < 7e-3, "the paper is not the card: {share}");
        pass(&mut app, Duration::from_secs(1));
        assert!(app.world().resource::<Preview>().tile().is_some());
        let first = snap(&mut app);
        pass(&mut app, Duration::from_secs(1));
        let second = snap(&mut app);
        let inside = |at| play.contains(at);
        let outside = |at| !play.contains(at);
        assert!(changed(&first, &second, inside) > 0.15, "nothing moves");
        assert!(changed(&still, &first, inside) > 0.6, "it is still faded");
        let share = changed(&still, &first, outside);
        // The edges of a card are smoothed in another way once it is cut.
        assert!(share < 1e-2, "the card changed as well: {share}");
        assert_eq!(changed(&first, &second, outside), 0.0);

        let join = Tile::Online(Entrance::Join);
        choose_tile(&mut app, join);
        app.update();
        let seen = snap(&mut app);
        let playing = app.world().resource::<Preview>().tile();
        assert_eq!(playing, Some(join), "it waits");
        let joined = hole(&mut app, join);
        pass(&mut app, Duration::from_secs(1));
        let last = snap(&mut app);
        assert!(changed(&seen, &last, |at| joined.contains(at)) > 0.15);
        assert!(changed(&seen, &last, |at| !joined.contains(at)) < 1e-2);
    }

    #[test]
    fn one_hole_opens_on_the_race_by_day() {
        check_one_hole_opens(Theme::Light);
    }

    #[test]
    fn one_hole_opens_on_the_race_by_night() {
        check_one_hole_opens(Theme::Dark);
    }

    fn check_an_engine_comes_out(theme: Theme) {
        let mut app = menu_of(theme, |_| {});
        let still = snap(&mut app);
        let settings = hole(&mut app, Tile::Settings);
        let inside = |at| settings.contains(at);
        choose_tile(&mut app, Tile::Settings);
        app.update();
        let closed = snap(&mut app);
        let shut = poses(app.world_mut());
        let known = pipelines(&app).len();
        pass(&mut app, Duration::from_millis(100));
        let begun = snap(&mut app);
        assert_ne!(poses(app.world_mut()), shut, "it waits");
        let share = changed(&closed, &begun, inside);
        assert!(IS_VIRTUAL || share > 0.01, "it is not drawn: {share}");
        pass(&mut app, Duration::from_secs(1));
        let open = snap(&mut app);
        assert!(changed(&closed, &open, inside) > 0.3);
        let posed = poses(app.world_mut());
        pass(&mut app, Duration::from_secs(1));
        let later = snap(&mut app);
        assert_ne!(poses(app.world_mut()), posed, "its parts stand still");
        let share = changed(&open, &later, inside);
        assert!(IS_VIRTUAL || share > 0.03, "it stands still: {share}");
        let outside = changed(&open, &later, |at| !inside(at));
        assert!(outside <= STRAY, "the menu changed as well: {outside}");
        assert_eq!(pipelines(&app)[known..], [""; 0]);

        choose_tile(&mut app, Tile::Play);
        app.update();
        let gone = snap(&mut app);
        assert!(changed(&still, &gone, inside) <= STRAY, "it stays open");
    }

    #[test]
    fn an_engine_comes_out_behind_the_settings_by_day() {
        check_an_engine_comes_out(Theme::Light);
    }

    #[test]
    fn an_engine_comes_out_behind_the_settings_by_night() {
        check_an_engine_comes_out(Theme::Dark);
    }

    fn ticks(app: &App) -> u32 {
        let race = app.world().resource::<Demo>().running().unwrap().race();
        race.tick().count()
    }

    #[test]
    fn the_race_stops_when_nobody_can_see_it() {
        let mut app = menu_of(Theme::Light, |_| {});
        let before = ticks(&app);
        pass(&mut app, Duration::from_millis(100));
        let played = ticks(&app);
        assert!(played > before);

        let focus = |app: &mut App, focused| {
            let world = app.world_mut();
            let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
            window.focused = focused;
        };
        let cameras = |app: &mut App| {
            let world = app.world_mut();
            world.query::<&Chase>().iter(world).count()
        };
        focus(&mut app, false);
        app.update();
        app.update();
        let still = snap(&mut app);
        for _ in 0..4 {
            pass(&mut app, Duration::from_millis(110));
            assert_eq!(changed(&still, &snap(&mut app), |_| true), 0.0);
        }
        assert_eq!((ticks(&app), cameras(&mut app)), (played, 0));
        focus(&mut app, true);
        app.update();
        pass(&mut app, Duration::from_secs(1));
        assert!(ticks(&app) > played);
        assert_eq!(cameras(&mut app), 1);
        choose_tile(&mut app, Tile::Settings);
        app.update();
        app.update();
        assert_eq!(cameras(&mut app), 0);
        let stopped = ticks(&app);
        pass(&mut app, Duration::from_secs(1));
        assert_eq!(ticks(&app), stopped, "no race is seen through the settings");
    }

    #[test]
    fn the_tiles_keep_their_pictures_when_nothing_may_move() {
        let mut app = menu_of(Theme::Light, |settings| settings.previews = Previews::Still);
        let before = develop(&mut app).pixels;
        pass(&mut app, Duration::from_secs(2));
        assert_eq!(changed(&before, &snap(&mut app), |_| true), 0.0);
        assert_eq!(pictures(&mut app), [Visibility::Inherited; 4]);
    }

    #[test]
    fn a_race_starts_from_a_preview_and_finds_its_pictures_again() {
        let mut app = menu_of(Theme::Light, |_| {});
        pass(&mut app, Duration::from_secs(1));
        let scene = app.world().resource::<Stills>().scene();
        go(&mut app, Screen::Race);
        assert_eq!(*app.world().resource::<Preview>(), Preview::Still);
        let world = app.world_mut();
        assert_eq!(world.query::<&Onlooker>().iter(world).count(), 0);
        app.update();
        go(&mut app, Screen::Lobby);
        app.update();
        assert_eq!(curtains(&mut app), 0);
        let stills = app.world().resource::<Stills>();
        assert!(stills.are_taken() && stills.scene() == scene);

        let resize = |app: &mut App, width, height| {
            let world = app.world_mut();
            let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
            window.resolution.set_physical_resolution(width, height);
            app.update();
        };
        resize(&mut app, 680, 380);
        assert!(!app.world().resource::<Stills>().are_taken());
        assert_eq!(pictures(&mut app), [Visibility::Inherited; 4]);
        assert_eq!(curtains(&mut app), 0);
        // Another layout has new tiles.
        resize(&mut app, 512, 384);
        assert_eq!(curtains(&mut app), 4);
    }

    /// Where a part of a curtain is, from the corner of its hole, in shares of its size.
    #[derive(Debug)]
    struct Part {
        place: Rect,
        color: Color,
        /// From the upper left one, clockwise.
        round: [bool; 4],
    }

    /// What the curtain of a tile draws, from back to front, and the size of a pixel.
    fn parts(app: &mut App, tile: Tile) -> (Vec<Part>, f32) {
        let world = app.world_mut();
        let mut holes = world.query::<(&Shows, &Children)>();
        let (_, inside) = holes
            .iter(world)
            .find(|(shows, _)| shows.0 == tile)
            .unwrap();
        let mut curtains = inside.iter();
        let curtain = curtains.find(|id| world.get::<curtain::Curtain>(*id).is_some());
        let curtain = curtain.unwrap();
        assert!(
            world.get::<ZIndex>(curtain).unwrap().0 < 0,
            "it hides the title"
        );
        let mut children = world.query::<&Children>();
        let mut nodes =
            world.query::<(&ComputedNode, &UiGlobalTransform, Option<&BackgroundColor>)>();
        let (whole, at, _) = nodes.get(world, curtain).unwrap();
        let (size, back) = (whole.size(), at.affine().inverse());
        let below = children.query(world);
        let below: Vec<_> = below.iter_descendants_depth_first(curtain).collect();
        let parts = below.into_iter().filter_map(|id| {
            let (node, at, color) = nodes.get(world, id).unwrap();
            let middle = back.transform_point2(at.translation) / size + 0.5;
            let radii = node.border_radius;
            let round = [
                radii.top_left,
                radii.top_right,
                radii.bottom_right,
                radii.bottom_left,
            ];
            Some(Part {
                place: Rect::from_center_size(middle, node.size() / size),
                color: color
                    .map(|color| color.0)
                    .filter(|color| *color != Color::NONE)?,
                round: round.map(|radius| radius.max_element() > 0.0),
            })
        });
        (parts.collect(), 1.0 / size.min_element())
    }

    fn check_parts(app: &mut App, tile: Tile, wanted: &[Part]) {
        let (parts, pixel) = parts(app, tile);
        assert_eq!(parts.len(), wanted.len(), "{tile:?}");
        for (n, (part, wanted)) in parts.iter().zip(wanted).enumerate() {
            let what = format!("{n} of {tile:?}: {part:?}, not {wanted:?}");
            let away = |a: Vec2, b: Vec2| (a - b).abs().max_element();
            assert!(
                away(part.place.min, wanted.place.min) < 2.0 * pixel,
                "{what}"
            );
            assert!(
                away(part.place.max, wanted.place.max) < 2.0 * pixel,
                "{what}"
            );
            assert_eq!(
                (part.color, part.round),
                (wanted.color, wanted.round),
                "{what}"
            );
        }
    }

    /// The pieces of a sheet of this many columns and rows, round at the corners of the hole only.
    fn pieces(sheet: Rect, count: UVec2, color: impl Fn(UVec2) -> Color) -> Vec<Part> {
        let round = |place: Rect| {
            let [left, top] = [place.min.x, place.min.y].map(|side| side < 1e-3);
            let [right, bottom] = [place.max.x, place.max.y].map(|side| side > 1.0 - 1e-3);
            [top && left, top && right, bottom && right, bottom && left]
        };
        let size = sheet.size() / count.as_vec2();
        let at = (0..count.y).flat_map(|y| (0..count.x).map(move |x| uvec2(x, y)));
        at.map(|at| {
            let from = sheet.min + at.as_vec2() * size;
            let place = Rect::from_corners(from, from + size);
            Part {
                place,
                color: color(at),
                round: round(place),
            }
        })
        .collect()
    }

    #[test]
    fn each_curtain_covers_its_hole() {
        use crate::paint::{INK, PAPER};
        use curtain::{FOLDS, FRINGE, HANDLE, SLATS, TOOLBOX};
        let mut app = begun(Theme::Light, |_| {});
        app.update();
        app.update();
        let whole = Rect::new(0.0, 0.0, 1.0, 1.0);

        let height = hole_height(&mut app, Tile::Play);
        let mut cloth = Vec::new();
        for (from, to) in [(0.0, 0.505), (0.495, 1.0)] {
            let half = Rect::new(from, 0.0, to, 1.0);
            cloth.extend(pieces(half, UVec2::ONE, |_| FOLDS[1]));
            cloth.extend(pieces(half, uvec2(11, 1), |at| FOLDS[at.x as usize % 4]));
            let unit = SIZE.y as f32 / 100.0 / height;
            let fringe = Rect::new(from, 1.0 - 1.8 * unit, to, 1.0 - unit);
            cloth.extend(pieces(fringe, UVec2::ONE, |_| FRINGE));
        }
        check_parts(&mut app, Tile::Play, &cloth);

        let mut shutter = pieces(whole, UVec2::ONE, |_| SLATS[1]);
        shutter.extend(pieces(whole, uvec2(1, 10), |at| match at.y {
            9 => HANDLE,
            y => SLATS[y as usize % 2],
        }));
        check_parts(&mut app, Tile::Online(Entrance::Create), &shutter);

        let mut flag = pieces(whole, UVec2::ONE, |_| PAPER);
        flag.extend(pieces(whole, uvec2(5, 7), |at| {
            if (at.x + at.y).is_multiple_of(2) {
                INK
            } else {
                PAPER
            }
        }));
        check_parts(&mut app, Tile::Online(Entrance::Join), &flag);

        let unit = SIZE.y as f32 / 100.0 / hole_height(&mut app, Tile::Settings);
        let mut toolbox = Vec::new();
        for (half, edge) in [((0.0, 0.505), 0.505 - 0.5 * unit), ((0.495, 1.0), 0.495)] {
            let row = |from: f32, to: f32| Rect::new(0.0, from, 1.0, to);
            toolbox.extend(pieces(row(half.0, half.1), UVec2::ONE, |_| TOOLBOX));
            toolbox.extend(pieces(row(edge, edge + 0.5 * unit), UVec2::ONE, |_| HANDLE));
            let middle = vec2(0.5, 0.5 * (half.0 + half.1));
            toolbox.push(Part {
                place: Rect::from_center_size(middle, vec2(0.34, 1.6 * unit)),
                color: HANDLE,
                round: [true; 4],
            });
        }
        check_parts(&mut app, Tile::Settings, &toolbox);
    }

    fn hole_height(app: &mut App, tile: Tile) -> f32 {
        let world = app.world_mut();
        let mut holes = world.query::<(&Shows, &ComputedNode)>();
        let mut holes = holes.iter(world);
        holes.find(|(shows, _)| shows.0 == tile).unwrap().1.size().y
    }

    #[test]
    fn curtains_open_on_the_pictures_once() {
        let mut app = curtained(Theme::Light, |_| {});
        assert_eq!(curtains(&mut app), 4);
        let tiles = [
            Tile::Play,
            Tile::Online(Entrance::Create),
            Tile::Online(Entrance::Join),
            Tile::Settings,
        ];
        let place = tiles.map(|tile| hole(&mut app, tile));
        let closed = snap(&mut app);
        pass(&mut app, Duration::from_millis(350));
        let halfway = snap(&mut app);
        let away = |at| !place.iter().any(|hole| hole.contains(at));
        assert_eq!(changed(&closed, &halfway, away), 0.0, "it is seen outside");
        pass(&mut app, Duration::from_millis(600));
        assert_eq!(curtains(&mut app), 0);
        let open = snap(&mut app);
        for place in place {
            let inside = |at| place.contains(at);
            let begun = changed(&closed, &halfway, inside);
            assert!((0.1..0.9).contains(&begun), "{begun}");
            assert!(changed(&halfway, &open, inside) > 0.1);
            assert!(changed(&closed, &open, inside) > 0.7, "it hides nothing");
        }
    }

    #[test]
    fn curtains_do_not_move_when_nothing_may() {
        let mut app = curtained(Theme::Light, |settings| settings.previews = Previews::Still);
        app.update();
        assert_eq!(curtains(&mut app), 0);
    }
}
