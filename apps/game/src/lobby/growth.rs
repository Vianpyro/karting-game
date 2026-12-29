//! The hole of the first tile grows to the whole screen when a race starts, over the race itself.

use std::time::Duration;

use bevy::camera::SubCameraView;
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use bevy::window::PrimaryWindow;

use super::curtain::stroke;
use super::preview::{Pane, Shows};
use super::{Build, Tile};
use crate::Screen;
use crate::cardboard::{Sheet, whole};
use crate::cutout::{Cut, Cutout};
use crate::direct::Direct;
use crate::race::{Driving, Show};
use crate::settings::{Previews, Settings};
use crate::views::{self, Arrange, View};

const LASTS: Duration = Duration::from_millis(400);
/// Above the views and the board of a race.
const ABOVE: isize = 100;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Frame>()
        .add_systems(Update, measure.after(Build).run_if(in_state(Screen::Lobby)))
        .add_systems(
            OnEnter(Screen::Race),
            begin
                .in_set(Show)
                .after(views::spawn)
                .run_if(resource_exists::<Assets<Cutout>>),
        )
        .add_systems(
            Update,
            (grow, uncover)
                .chain()
                .in_set(Arrange)
                .before(views::lay_out)
                .run_if(resource_exists::<Driving>),
        );
}

/// Where the first tile is, in shares of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Resource)]
enum Frame {
    #[default]
    Unknown,
    Around {
        hole: Rect,
        card: Rect,
    },
}

fn scaled(rect: Rect, by: Vec2) -> Rect {
    Rect {
        min: rect.min * by,
        max: rect.max * by,
    }
}

fn measure(
    window: Single<&Window, With<PrimaryWindow>>,
    holes: Query<(Entity, &Shows)>,
    parents: Query<&ChildOf>,
    sheets: Query<&Sheet>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut frame: ResMut<Frame>,
) {
    let window = window.physical_size().as_vec2();
    let place = |id| {
        let (node, at) = nodes.get(id).ok()?;
        let size = node.size() * at.matrix2.x_axis.length();
        let place = Rect::from_center_size(at.translation, size);
        (size.min_element() > 0.0).then(|| scaled(place, window.recip()))
    };
    let found = holes
        .iter()
        .find(|(_, shows)| shows.0 == Pane::Tile(Tile::Play));
    let found = found.and_then(|(hole, _)| {
        let is_card = |id: &Entity| matches!(sheets.get(*id), Ok(Sheet::Card));
        let card = parents.iter_ancestors(hole).find(is_card)?;
        Some(Frame::Around {
            hole: place(hole)?,
            card: place(card)?,
        })
    });
    frame.set_if_neq(found.unwrap_or_default());
}

/// What is left of the menu.
#[derive(Component)]
pub(crate) struct Growing {
    /// Sees nothing else.
    camera: Entity,
    since: Duration,
    hole: Rect,
    card: Rect,
}

impl Growing {
    pub(crate) fn done(&self, now: Duration) -> f32 {
        stroke(now.saturating_sub(self.since), LASTS)
    }

    /// The hole and the card, once this share of the way is done.
    fn at(&self, done: f32) -> [Rect; 2] {
        let hole = Rect {
            min: self.hole.min.lerp(Vec2::ZERO, done),
            max: self.hole.max.lerp(Vec2::ONE, done),
        };
        let grown = hole.size() / self.hole.size();
        let card = Rect {
            min: hole.min + (self.card.min - self.hole.min) * grown,
            max: hole.max + (self.card.max - self.hole.max) * grown,
        };
        [hole, card]
    }

    /// A hundredth of the smaller side of the screen, which grows with the card.
    fn unit(&self, done: f32, screen: Vec2) -> f32 {
        let [hole, _] = self.at(done);
        hole.width() / self.hole.width() * screen.min_element() / 100.0
    }
}

/// The part of the final picture that makes all of it fit in the hole.
fn seen_through(hole: Rect, screen: UVec2) -> SubCameraView {
    /// Bevy wants whole sizes, and the picture would tremble.
    const FINER: u32 = 64;
    SubCameraView {
        full_size: (hole.size() * FINER as f32).as_uvec2().max(UVec2::ONE),
        offset: -hole.min * FINER as f32,
        size: screen * FINER,
    }
}

fn begin(
    mut commands: Commands,
    (settings, time): (Res<Settings>, Res<Time<Real>>),
    mut frame: ResMut<Frame>,
    mut cutouts: ResMut<Assets<Cutout>>,
) {
    let Frame::Around { hole, card } = std::mem::take(&mut *frame) else {
        return;
    };
    if settings.previews == Previews::Still {
        return;
    }
    let camera = Camera {
        order: ABOVE,
        ..default()
    };
    let leaves = DespawnOnExit(Screen::Race);
    let camera = (leaves.clone(), Camera2d, Msaa::Off, Direct, camera);
    let camera = commands.spawn(camera).id();
    let growing = Growing {
        camera,
        since: time.elapsed(),
        hole,
        card,
    };
    commands
        .spawn((leaves, growing, whole(), UiTargetCamera(camera)))
        .with_children(|sheets| {
            for sheet in [Sheet::Ground, Sheet::Card] {
                let blank = cutouts.add(Cutout { cut: default() });
                sheets.spawn((sheet, whole(), MaterialNode(blank)));
            }
        });
}

/// Draws the first view as it will be, but smaller, and nothing over it.
fn grow(
    mut commands: Commands,
    time: Res<Time<Real>>,
    window: Single<&Window, With<PrimaryWindow>>,
    growing: Query<(Entity, &Growing)>,
    mut views: Query<(&View, &mut Camera)>,
    mut roots: Query<(&UiTargetCamera, &mut Visibility)>,
) {
    let Ok((sheets, growing)) = growing.single() else {
        return;
    };
    let done = growing.done(time.elapsed());
    let is_over = done >= 1.0;
    let screen = window.physical_size();
    let [hole, _] = growing.at(done).map(|at| scaled(at, screen.as_vec2()));
    for (view, mut camera) in &mut views {
        camera.is_active = is_over || view.rank == 0;
        camera.sub_camera_view = (!is_over).then(|| seen_through(hole, screen));
    }
    for (_, mut shown) in roots.iter_mut().filter(|(by, _)| by.0 != growing.camera) {
        shown.set_if_neq(super::shown(is_over));
    }
    if is_over {
        commands.entity(growing.camera).despawn();
        commands.entity(sheets).despawn();
    }
}

fn uncover(
    (settings, time): (Res<Settings>, Res<Time<Real>>),
    window: Single<&Window, With<PrimaryWindow>>,
    growing: Single<&Growing>,
    sheets: Query<(&Sheet, &MaterialNode<Cutout>)>,
    mut cutouts: ResMut<Assets<Cutout>>,
) {
    let screen = window.physical_size().as_vec2();
    let done = growing.done(time.elapsed());
    let [hole, card] = growing.at(done).map(|at| scaled(at, screen));
    let unit = growing.unit(done, screen);
    for (sheet, paper) in &sheets {
        let place = match sheet {
            Sheet::Ground => Rect::from_corners(Vec2::ZERO, screen),
            Sheet::Card => card,
        };
        if let Some(mut paper) = cutouts.get_mut(&paper.0) {
            paper.cut = Cut::new(*sheet, settings.theme().palette(), unit, place, Some(hole));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::direct::tests::snap;
    use crate::lobby::preview::tests::{SIZE, STRAY, changed, menu_of, pass};
    use crate::set::tests::{join, pipelines};
    use crate::settings::Theme;

    fn growing() -> Growing {
        Growing {
            camera: Entity::PLACEHOLDER,
            since: Duration::ZERO,
            hole: Rect::new(0.1, 0.2, 0.5, 0.6),
            card: Rect::new(0.08, 0.16, 0.52, 0.8),
        }
    }

    #[test]
    fn a_tile_grows_without_a_change_of_shape() {
        let growing = growing();
        let [hole, card] = growing.at(0.0);
        assert!((hole.min - growing.hole.min).length() < 1e-6);
        assert!((card.max - growing.card.max).length() < 1e-6);
        let [hole, card] = growing.at(1.0);
        assert_eq!(hole, Rect::new(0.0, 0.0, 1.0, 1.0));
        assert!(card.contains(hole.min) && card.contains(hole.max));
        for n in 0..=10 {
            let [hole, card] = growing.at(n as f32 / 10.0);
            let shape = card.size() / hole.size();
            assert!((shape - vec2(1.1, 1.6)).length() < 1e-5, "{shape}");
        }
    }

    #[test]
    fn the_whole_picture_fits_in_the_hole() {
        let screen = uvec2(1280, 720);
        let hole = scaled(Rect::new(0.25, 0.5, 0.75, 1.0), screen.as_vec2());
        assert_eq!(hole, Rect::new(320.0, 360.0, 960.0, 720.0));
        let seen = seen_through(hole, screen);
        assert_eq!(2 * seen.full_size, seen.size);
        let from = seen.offset / seen.size.as_vec2();
        assert_eq!(from, vec2(-0.25, -0.5));
        let whole = seen_through(Rect::from_corners(Vec2::ZERO, screen.as_vec2()), screen);
        assert_eq!(whole.full_size, whole.size);

        let units = [0.0, 1.0].map(|done| growing().unit(done, screen.as_vec2()));
        assert!(
            (units[0] - 7.2).abs() < 1e-4 && (units[1] - 18.0).abs() < 1e-4,
            "{units:?}"
        );
    }

    /// The menu with a race playing, then this many players and the first frame of their race.
    fn started(players: usize, settings: impl FnOnce(&mut Settings)) -> App {
        let mut app = menu_of(Theme::Light, settings);
        while app.world().resource::<crate::players::LocalPlayers>().len() < players {
            join(&mut app);
        }
        pass(&mut app, Duration::from_millis(300));
        let mut next = app.world_mut().resource_mut::<NextState<Screen>>();
        next.set(Screen::Race);
        app.update();
        app
    }

    fn views(app: &mut App) -> Vec<(bool, Option<URect>)> {
        let world = app.world_mut();
        let mut views = world.query::<(&View, &Camera)>();
        let mut views: Vec<_> = views.iter(world).collect();
        views.sort_by_key(|(view, _)| view.rank);
        let seen = |(_, camera): (_, &Camera)| (camera.is_active, camera.physical_viewport_rect());
        views.into_iter().map(seen).collect()
    }

    fn is_growing(app: &mut App) -> bool {
        let world = app.world_mut();
        world.query::<&Growing>().iter(world).next().is_some()
    }

    #[test]
    fn a_race_grows_out_of_its_tile() {
        let mut app = started(1, |_| {});
        assert!(is_growing(&mut app));
        let world = app.world_mut();
        let mut views_of = world.query_filtered::<Entity, With<View>>();
        let view = views_of.single(world).unwrap();
        let text = world.spawn((Node::default(), UiTargetCamera(view))).id();
        let seen = |app: &App| app.world().get::<Visibility>(text).copied();
        let known = pipelines(&app).len();
        let paper = Theme::Light.palette().ground.to_srgba().to_u8_array();
        let around = |pixels: &[u8]| {
            let [r, g, b, _] = paper;
            let is_paper = |pixel: &&[u8]| {
                let near = |(a, b): (&u8, &u8)| a.abs_diff(*b) < 3;
                pixel.iter().zip(&[b, g, r]).all(near)
            };
            let count = pixels.chunks(4).filter(is_paper).count();
            count as f32 / (SIZE.x * SIZE.y) as f32
        };
        let first = around(&snap(&mut app));
        assert!(first > 0.4, "{first}");
        pass(&mut app, Duration::from_millis(200));
        let middle = around(&snap(&mut app));
        assert!(middle < 0.8 * first, "{middle}");
        assert_eq!(seen(&app), Some(Visibility::Hidden));
        pass(&mut app, Duration::from_millis(250));
        assert!(!is_growing(&mut app));
        let last = snap(&mut app);
        assert!(around(&last) < 0.01);
        assert_eq!(pipelines(&app)[known..], [""; 0]);

        assert_eq!(seen(&app), Some(Visibility::Inherited));
        assert_eq!(
            views(&mut app),
            [(true, Some(URect::from_corners(UVec2::ZERO, SIZE)))]
        );
    }

    #[test]
    fn the_picture_splits_once_it_is_full() {
        let mut app = started(2, |settings| settings.governance = sim::Governance::Host);
        let whole = Some(URect::from_corners(UVec2::ZERO, SIZE));
        let seen = views(&mut app);
        assert_eq!(
            seen.iter().map(|view| view.0).collect::<Vec<_>>(),
            [true, false]
        );
        assert_eq!(seen.first().and_then(|view| view.1), whole);
        pass(&mut app, Duration::from_millis(450));
        let seen = views(&mut app);
        assert!(
            seen.iter().all(|view| view.0 && view.1 != whole),
            "{seen:?}"
        );
    }

    #[test]
    fn a_race_opens_at_once_when_nothing_may_move() {
        let mut app = started(1, |settings| settings.previews = Previews::Still);
        assert!(!is_growing(&mut app));
        assert_eq!(
            views(&mut app),
            [(true, Some(URect::from_corners(UVec2::ZERO, SIZE)))]
        );
        let before = snap(&mut app);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        assert!(changed(&before, &snap(&mut app), |_| true) <= STRAY);
    }
}
