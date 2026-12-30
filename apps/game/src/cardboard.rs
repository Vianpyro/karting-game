//! What the menus are cut from: cardboard with a corrugated edge, stickers and paper keys. Sizes are
//! in hundredths of the smallest side of the window.

use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};
use std::thread;

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::UiSystems;
use bevy::window::PrimaryWindow;
use track::{Cup, Track, TrackId};

use crate::chart::Chart;
use crate::choice::{Offer, read_catalogue};
use crate::cutout;
use crate::lobby::{Goal, Target};
use crate::menu::{Desk, is_seen};
use crate::paint::{GameFont, INK, PAPER, Palette};
use crate::settings::{Settings, Theme};

/// Of the edge, below a card.
pub(crate) const EDGE: f32 = 1.7;
/// Of the white border around the letters of a sticker.
const BORDER: f32 = 0.75;
/// How many times letters are drawn around themselves to make that border.
const AROUND: usize = 16;
const TILT: f32 = -0.7;
const LIFTED: f32 = 1.012;
/// Seconds a card takes to follow the mouse.
const FOLLOWS: f32 = 0.12;

pub(super) fn plugin(app: &mut App) {
    cutout::plugin(app);
    app.init_resource::<Supplies>()
        .init_resource::<Desk>()
        .add_systems(
            PostUpdate,
            (hang_maps, (reprint, tile).run_if(is_seen)).before(UiSystems::Prepare),
        );
}

/// The pictures that cards are made with.
#[derive(Resource)]
pub(crate) struct Supplies {
    /// In the order of the themes.
    edges: [Handle<Image>; 2],
    squares: Handle<Image>,
    /// In the order of the catalogue.
    maps: Vec<Map>,
}

/// The outline of a track, drawn on another thread.
struct Map {
    track: TrackId,
    picture: Handle<Image>,
    drawing: Arc<Sketch>,
}

struct Sketch {
    source: String,
    drawn: OnceLock<Option<(Chart, Image)>>,
}

impl Sketch {
    /// Whoever needs it first waits for it.
    fn drawn(&self) -> Option<&(Chart, Image)> {
        let draw = || {
            let track = Track::parse(&self.source).ok()?;
            let chart = Chart::of(&track);
            Some((chart, chart.draw(&track)))
        };
        self.drawn.get_or_init(draw).as_ref()
    }
}

/// Puts each map in the world once it is drawn.
fn hang_maps(supplies: Res<Supplies>, mut hung: Local<usize>, mut images: ResMut<Assets<Image>>) {
    // The first pictures of the menu show the first map, so they wait for it.
    if let Some(first) = supplies.maps.first().filter(|_| *hung == 0) {
        first.drawing.drawn();
    }
    while let Some(map) = supplies.maps.get(*hung)
        && let Some(drawn) = map.drawing.drawn.get()
    {
        *hung += 1;
        if let Some((_, picture)) = drawn
            && let Err(e) = images.insert(&map.picture, picture.clone())
        {
            warn!("the menu has no map: {e}");
        }
    }
}

impl FromWorld for Supplies {
    fn from_world(world: &mut World) -> Self {
        // Whichever plugin comes first, its tracks are drawn from the start.
        read_catalogue(world);
        let tracks: Vec<_> = match world.get_resource::<Offer>() {
            Some(offer) => offer.cups().flat_map(Cup::tracks).cloned().collect(),
            None => Vec::new(),
        };
        let mut images = world.resource_mut::<Assets<Image>>();
        let maps: Vec<_> = tracks
            .into_iter()
            .map(|track| Map {
                track: track.id,
                picture: images.reserve_handle(),
                drawing: Arc::new(Sketch {
                    source: track.source,
                    drawn: OnceLock::new(),
                }),
            })
            .collect();
        // Drawn while the graphics card gets ready.
        let drawings: Vec<_> = maps.iter().map(|map| map.drawing.clone()).collect();
        thread::spawn(move || {
            for drawing in drawings {
                drawing.drawn();
            }
        });
        Self {
            edges: [Theme::Light, Theme::Dark].map(|theme| images.add(edge(theme.palette()))),
            squares: images.add(squares()),
            maps,
        }
    }
}

fn picture(size: UVec2, pixel: impl Fn(UVec2) -> Color) -> Image {
    let places = (0..size.y).flat_map(|y| (0..size.x).map(move |x| UVec2::new(x, y)));
    let pixels = places.flat_map(|at| pixel(at).to_srgba().to_u8_array());
    Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            ..default()
        },
        TextureDimension::D2,
        pixels.collect(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// One wave of the paper between two sheets.
fn edge(palette: Palette) -> Image {
    const SIZE: UVec2 = UVec2::new(48, 32);
    const SHEET: f32 = 0.18;
    let hollow = Color::srgb_u8(65, 41, 15);
    let wave = Color::srgb_u8(185, 138, 85);
    picture(SIZE, |at| {
        let at = (at.as_vec2() + 0.5) / SIZE.as_vec2();
        if at.y < SHEET || at.y > 1.0 - SHEET {
            return palette.cut;
        }
        let turn = at.x * TAU;
        let slope = 0.3 * TAU * turn.sin() * SIZE.y as f32 / SIZE.x as f32;
        let far = (at.y - 0.5 - 0.3 * turn.cos()).abs() / (1.0 + slope * slope).sqrt();
        let covered = ((0.13 - far) * SIZE.y as f32 + 0.5).clamp(0.0, 1.0);
        hollow.mix(&wave, covered)
    })
}

/// Two dark squares out of four.
fn squares() -> Image {
    let mut image = picture(UVec2::splat(2), |at| {
        Color::WHITE.with_alpha(((at.x + at.y) % 2) as f32)
    });
    image.sampler = ImageSampler::nearest();
    image
}

/// Repeats a picture along a node, each time over this width.
#[derive(Component)]
pub(crate) struct Tiled(f32);

fn tile(
    window: Query<&Window, With<PrimaryWindow>>,
    images: Res<Assets<Image>>,
    mut nodes: Query<(&Tiled, &mut ImageNode)>,
) {
    let Ok(window) = window.single() else { return };
    let unit = window.physical_size().min_element() as f32 / 100.0;
    for (Tiled(width), mut node) in &mut nodes {
        let Some(image) = images.get(&node.image) else {
            continue;
        };
        let mode = NodeImageMode::Tiled {
            tile_x: true,
            tile_y: false,
            stretch_value: width * unit / image.width() as f32,
        };
        if node.image_mode != mode {
            node.image_mode = mode;
        }
    }
}

/// A card that leans once chosen. From 0, lying flat, to 1.
#[derive(Component, Default)]
pub(crate) struct Lift(f32);

/// Around something, and only seen once it is chosen.
#[derive(Component)]
pub(crate) struct Mark(pub(crate) Goal);

pub(crate) enum Pace {
    AtOnce,
    /// With the mouse, which passes over many things.
    Eased,
}

impl Lift {
    pub(crate) fn follow(&mut self, is_chosen: bool, pace: Pace, seconds: f32) -> UiTransform {
        let goal = f32::from(is_chosen);
        self.0 = match pace {
            Pace::AtOnce => goal,
            Pace::Eased => {
                let step = seconds / FOLLOWS;
                self.0 + (goal - self.0).clamp(-step, step)
            }
        };
        let eased = 1.0 - (1.0 - self.0).powi(2);
        UiTransform {
            rotation: Rot2::degrees(TILT * eased),
            scale: Vec2::splat(1.0 + (LIFTED - 1.0) * eased),
            ..default()
        }
    }
}

/// Cardboard that hides what the game draws below the menu.
#[derive(Clone, Copy, Component)]
pub(crate) enum Sheet {
    Ground,
    Card,
}

impl Sheet {
    /// Its own, then that of its shadow.
    pub(crate) fn colors(self, palette: Palette) -> (Color, Color) {
        match self {
            Self::Ground => (palette.ground, Color::NONE),
            Self::Card => (palette.card, palette.shadow),
        }
    }
}

/// Letters cut out with a white border.
#[derive(Component)]
#[require(Node)]
pub(crate) struct Sticker(pub(crate) String);

/// Which one of the texts of a sticker takes its room.
fn reprint(stickers: Query<(&Sticker, &Children), Changed<Sticker>>, mut texts: Query<&mut Text>) {
    for (sticker, layers) in &stickers {
        for layer in layers {
            if let Ok(mut text) = texts.get_mut(*layer) {
                text.set_if_neq(Text(sticker.0.clone()));
            }
        }
    }
}

/// Cuts everything of one theme.
#[derive(Clone, Copy)]
pub(crate) struct Kit<'a> {
    pub(crate) font: &'a GameFont,
    pub(crate) supplies: &'a Supplies,
    pub(crate) theme: Theme,
}

/// What a system cuts with.
#[derive(SystemParam)]
pub(crate) struct Workbench<'w> {
    font: Res<'w, GameFont>,
    supplies: Res<'w, Supplies>,
    pub(crate) settings: Res<'w, Settings>,
}

impl Workbench<'_> {
    pub(crate) fn kit(&self) -> Kit<'_> {
        Kit {
            font: &self.font,
            supplies: &self.supplies,
            theme: self.settings.theme(),
        }
    }
}

pub(crate) fn whole() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: vmin(0),
        right: vmin(0),
        top: vmin(0),
        bottom: vmin(0),
        ..default()
    }
}

impl Kit<'_> {
    pub(crate) fn palette(&self) -> Palette {
        self.theme.palette()
    }

    pub(crate) fn text(&self, words: impl ToString, size: f32) -> impl Bundle {
        self.ink(words, size, self.palette().text)
    }

    pub(crate) fn ink(&self, words: impl ToString, size: f32, color: Color) -> impl Bundle {
        (
            Text(words.to_string()),
            self.font.sized(FontSize::VMin(size)),
            TextColor(color),
        )
    }

    /// A word on a paper key.
    pub(crate) fn key(&self, parent: &mut ChildSpawnerCommands, label: &str, size: f32) {
        let key = Node {
            padding: UiRect::axes(vmin(1.1), vmin(0.1)),
            border: UiRect {
                bottom: vmin(0.4),
                ..UiRect::all(vmin(0.15))
            },
            border_radius: BorderRadius::all(vmin(0.7)),
            flex_shrink: 0.0,
            ..default()
        };
        let edge = INK.with_alpha(0.35);
        parent
            .spawn((
                key,
                BackgroundColor(self.palette().paper),
                BorderColor::all(edge),
            ))
            .with_child((self.ink(label, size * 0.92, INK), TextLayout::no_wrap()));
    }

    /// Something to press on a card.
    pub(crate) fn button(
        &self,
        parent: &mut ChildSpawnerCommands,
        label: &str,
        goal: Goal,
        parts: impl Bundle,
    ) {
        let node = Node {
            min_width: vmin(5.4),
            padding: UiRect::axes(vmin(1.7), vmin(0.75)),
            border_radius: BorderRadius::all(vmin(1)),
            justify_content: JustifyContent::Center,
            flex_shrink: 0.0,
            ..default()
        };
        parent
            .spawn((
                node,
                BackgroundColor(self.palette().paper),
                Target(goal),
                parts,
            ))
            .with_child((self.ink(label, 3.0, INK), TextLayout::no_wrap()));
    }

    pub(crate) fn sticker(
        &self,
        parent: &mut ChildSpawnerCommands,
        words: &str,
        size: f32,
        parts: impl Bundle,
    ) {
        let shade = self.palette().cut.mix(&Color::BLACK, 0.55);
        let layer = |color, at: Vec2| {
            let node = Node {
                position_type: PositionType::Absolute,
                left: vmin(at.x),
                top: vmin(at.y),
                ..default()
            };
            let text = self.ink(words, size, color);
            (text, TextLayout::no_wrap(), node)
        };
        let around = |n: usize, of: usize| Vec2::from_angle(TAU * n as f32 / of as f32) * BORDER;
        parent
            .spawn((Sticker(words.into()), parts))
            .with_children(|sticker| {
                for n in 0..AROUND / 2 {
                    let at = around(n, AROUND / 2) + Vec2::Y * 0.35;
                    sticker.spawn(layer(shade, at));
                }
                for n in 0..AROUND {
                    sticker.spawn(layer(self.palette().paper, around(n, AROUND)));
                }
                sticker.spawn((self.ink(words, size, INK), TextLayout::no_wrap()));
            });
    }

    /// Cardboard. `node` says where it is and how it arranges what is inside.
    pub(crate) fn card(
        &self,
        parent: &mut ChildSpawnerCommands,
        node: Node,
        parts: impl Bundle,
        inside: impl FnOnce(&mut ChildSpawnerCommands),
    ) {
        let palette = self.palette();
        let shadow = BoxShadow::new(
            palette.shadow,
            vmin(0),
            vmin(EDGE + 0.6),
            vmin(0),
            vmin(1.4),
        );
        let node = Node {
            margin: UiRect::bottom(vmin(EDGE)),
            border_radius: BorderRadius::top(vmin(1.4)),
            min_width: vmin(0),
            min_height: vmin(0),
            ..node
        };
        let edge = Node {
            position_type: PositionType::Absolute,
            left: vmin(0),
            right: vmin(0),
            top: percent(100),
            height: vmin(EDGE),
            ..default()
        };
        let texture = self.supplies.edges[self.theme as usize].clone();
        parent
            .spawn((
                node,
                Sheet::Card,
                BackgroundColor(palette.card),
                shadow,
                parts,
            ))
            .with_children(|card| {
                card.spawn((edge, ImageNode::new(texture), Tiled(2.6)));
                inside(card);
            });
    }

    /// The line around a chosen card, or around a chosen hole of one.
    pub(crate) fn mark(&self, parent: &mut ChildSpawnerCommands, goals: &[Goal], of: Marked) {
        let (out, below, radius) = match of {
            Marked::Card => (1.5, 1.5 + EDGE, 2.4),
            Marked::Hole => (0.9, 0.9, 1.6),
        };
        for goal in goals {
            let node = Node {
                left: vmin(-out),
                right: vmin(-out),
                top: vmin(-out),
                bottom: vmin(-below),
                border: UiRect::all(vmin(0.9)),
                border_radius: BorderRadius::all(vmin(radius)),
                ..whole()
            };
            let color = BorderColor::all(self.palette().mark);
            parent.spawn((node, color, Mark(*goal), Visibility::Hidden));
        }
    }

    /// The map of a track, over the whole of a hole.
    pub(crate) fn outline(
        &self,
        hole: &mut ChildSpawnerCommands,
        drawing: Drawing,
        parts: impl Bundle,
    ) {
        if let Some(shown) = self.supplies.map_of(drawing)
            && let Some((chart, _)) = shown.drawing.drawn()
        {
            let part = drawing.part(chart);
            let size = part.size();
            let map = ImageNode::new(shown.picture.clone()).with_rect(part);
            let place = Node {
                border_radius: BorderRadius::all(vmin(0.8)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                overflow: Overflow::clip(),
                ..whole()
            };
            hole.spawn((Outline, place, parts))
                .with_child((map, drawing.node(size.x / size.y)));
        }
    }

    /// Where the game is seen through a card, with a part of the track drawn on the bottom.
    pub(crate) fn hole<'a>(
        &self,
        parent: &mut ChildSpawnerCommands,
        node: Node,
        drawing: impl Into<Option<Drawing<'a>>>,
        parts: impl Bundle,
        inside: impl FnOnce(&mut ChildSpawnerCommands),
    ) {
        let node = Node {
            border_radius: BorderRadius::all(vmin(0.8)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            min_width: vmin(0),
            min_height: vmin(0),
            ..node
        };
        let shade = Color::srgba_u8(20, 10, 0, 140);
        let shade = LinearGradient::to_bottom(vec![
            ColorStop::new(shade, vmin(0)),
            ColorStop::new(shade.with_alpha(0.0), vmin(2.4)),
        ]);
        let cover = Node {
            border_radius: BorderRadius::all(vmin(0.8)),
            ..whole()
        };
        parent
            .spawn((node, BackgroundColor(self.palette().cut), parts))
            .with_children(|hole| {
                if let Some(drawing) = drawing.into() {
                    self.outline(hole, drawing, ());
                }
                hole.spawn((cover, BackgroundGradient::from(shade)));
                inside(hole);
            });
    }

    /// The chequered band that closes a screen.
    pub(crate) fn band(&self, parent: &mut ChildSpawnerCommands) {
        let node = Node {
            top: auto(),
            height: vmin(3.4),
            ..whole()
        };
        let image = ImageNode::new(self.supplies.squares.clone()).with_color(self.palette().text);
        parent.spawn((node, image, Tiled(3.4)));
    }
}

/// Holds the map of a hole.
#[derive(Component)]
pub(crate) struct Outline;

pub(crate) enum Marked {
    Card,
    Hole,
}

/// Which part of the track is drawn, until the game itself is seen there.
#[derive(Clone, Copy)]
pub(crate) enum Drawing<'a> {
    Whole(&'a TrackId),
    /// Of the first track.
    Start(Across),
}

/// Which sides of a hole the drawing reaches.
#[derive(Clone, Copy)]
pub(crate) enum Across {
    Width,
    Height,
}

impl Supplies {
    fn map_of(&self, drawing: Drawing) -> Option<&Map> {
        match drawing {
            Drawing::Whole(track) => self.maps.iter().find(|map| map.track == *track),
            Drawing::Start(_) => self.maps.first(),
        }
    }
}

impl Drawing<'_> {
    /// In metres on the ground.
    fn part(self, chart: &Chart) -> Rect {
        let (from, to) = match self {
            Self::Whole(_) => (Vec2::splat(-1e4), Vec2::splat(1e4)),
            Self::Start(_) => (vec2(40.0, -146.0), vec2(180.0, 14.0)),
        };
        chart.part(from, to)
    }

    fn node(self, ratio: f32) -> Node {
        let (width, height) = match self {
            Self::Whole(_) => (auto(), percent(84)),
            Self::Start(Across::Height) => (auto(), percent(100)),
            Self::Start(Across::Width) => (percent(100), auto()),
        };
        Node {
            width,
            height,
            max_width: match self {
                Self::Whole(_) => percent(92),
                _ => auto(),
            },
            aspect_ratio: Some(ratio),
            flex_shrink: 0.0,
            ..default()
        }
    }
}

/// A disc with a cross, for a station that is not connected. It is drawn in vmin, and centred.
pub(crate) fn unlinked(parent: &mut ChildSpawnerCommands, size: f32) {
    let disc = Node {
        width: vmin(size),
        height: vmin(size),
        border_radius: BorderRadius::MAX,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    };
    let bar = Node {
        position_type: PositionType::Absolute,
        width: vmin(0.14 * size),
        height: vmin(0.64 * size),
        border_radius: BorderRadius::all(vmin(0.07 * size)),
        ..default()
    };
    parent
        .spawn((disc, BackgroundColor(INK)))
        .with_children(|disc| {
            for turn in [45.0, -45.0] {
                disc.spawn((
                    bar.clone(),
                    BackgroundColor(PAPER),
                    UiTransform::from_rotation(Rot2::degrees(turn)),
                ));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_follows_the_mouse_and_obeys_the_keys() {
        let mut lift = Lift::default();
        let flat = UiTransform::default();
        let up = Lift::default().follow(true, Pace::AtOnce, 0.0);
        assert!(up.scale.x > 1.0 && up.rotation.as_degrees() < -0.6);
        let halfway = lift.follow(true, Pace::Eased, 0.03);
        assert!(halfway.scale.x > 1.0 && halfway.scale.x < up.scale.x);
        assert_eq!(lift.follow(true, Pace::Eased, 0.1), up);
        assert_ne!(lift.follow(false, Pace::Eased, 0.03), flat);
        assert_eq!(lift.follow(false, Pace::AtOnce, 0.0), flat);
    }

    #[test]
    fn every_track_has_a_map_whichever_plugin_comes_first() {
        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        let supplies = Supplies::from_world(&mut world);
        let tracks = world.resource::<Offer>().cups().flat_map(Cup::tracks);
        assert!(!supplies.maps.is_empty());
        assert!(
            tracks
                .map(|track| &track.id)
                .eq(supplies.maps.iter().map(|map| &map.track))
        );
    }

    #[test]
    fn an_edge_repeats_without_a_seam() {
        for theme in [Theme::Light, Theme::Dark] {
            let edge = edge(theme.palette());
            let pixel = |x: u32, y: u32| edge.pixel_bytes(UVec3::new(x, y, 0)).map(<[u8]>::to_vec);
            for y in 0..edge.height() {
                let [first, last] = [0, edge.width() - 1].map(|x| pixel(x, y));
                let (first, last) = first.ok().zip(last.ok()).unwrap_or_default();
                let apart = first.iter().zip(&last).map(|(a, b)| a.abs_diff(*b)).max();
                assert!(apart.is_some_and(|apart| apart < 40), "{y}: {apart:?}");
            }
        }
    }
}
