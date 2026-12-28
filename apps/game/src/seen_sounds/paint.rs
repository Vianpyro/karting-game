//! Draws the dots of all the views from one buffer, in one shape on the graphics card.

use std::iter;

use bevy::asset::{RenderAssetUsages, embedded_asset};
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::ecs::system::RunSystemOnce;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    TextureDimension, TextureFormat,
};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;
use track::GRID_PLACES;

use super::{Cloud, Dot, Noise, ROOM};
use crate::paint::INK;
use crate::race::Driving;
use crate::settings::{Settings, SoundShapes};
use crate::views::{self, layer_of};

/// Pixels of the side of one shape in a picture.
const SIDE: u32 = 64;
/// Half that side, for a shape that reaches 1 from its middle. As in dots.wesl.
const EXTENT: f32 = 1.2;
/// Of the dark edge around a shape.
const RIM: f32 = 0.16;
/// Words of a `Dot` of dots.wesl.
const WORDS: usize = 12;
/// Above the surface, in metres.
const LIFT: f32 = 0.05;

pub(super) fn plugin(app: &mut App) {
    if app.world().contains_resource::<Assets<Shader>>() {
        embedded_asset!(app, "dots.wesl");
        app.add_plugins(MaterialPlugin::<Paint>::default())
            .add_systems(
                Update,
                draw.after(views::Arrange)
                    .run_if(resource_exists::<Driving>.and_then(resource_exists::<Dots>)),
            );
        // A race can begin before the systems of the start run.
        if let Err(e) = app.world_mut().run_system_once(prepare) {
            error!("sounds cannot be shown: {e}");
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Shape {
    Round,
    Diamond,
    Triangle,
    Cross,
}

impl Shape {
    const ALL: [Self; 4] = [Self::Round, Self::Diamond, Self::Triangle, Self::Cross];

    pub(super) fn of(noise: Noise, shapes: SoundShapes) -> Self {
        match (shapes, noise) {
            (SoundShapes::Round, _) | (_, Noise::Engine) => Self::Round,
            (_, Noise::Drift) => Self::Diamond,
            (_, Noise::Boost) => Self::Triangle,
            (_, Noise::Shock) => Self::Cross,
        }
    }

    /// How far a point is outside, or inside when it is negative.
    fn distance(self, at: Vec2) -> f32 {
        let around = at.abs();
        match self {
            Self::Round => at.length() - 1.0,
            Self::Diamond => (around.x + around.y - 1.1) * std::f32::consts::FRAC_1_SQRT_2,
            Self::Triangle => {
                let side = around.x * 0.866 + at.y * 0.5;
                side.max(-at.y) - 0.55
            }
            Self::Cross => {
                let bar = |along: f32, across: f32| (along - 1.0).max(across - 0.36);
                bar(around.x, around.y).min(bar(around.y, around.x))
            }
        }
    }

    /// Its part of the pictures.
    pub(super) fn rect(self) -> Rect {
        let side = SIDE as f32;
        let left = f32::from(self as u8) * side;
        Rect::new(left, 0.0, left + side, side)
    }
}

pub(super) fn color(noise: Noise) -> Color {
    match noise {
        Noise::Engine => Color::srgb(0.35, 0.95, 0.65),
        Noise::Drift => Color::srgb(1.0, 0.86, 0.15),
        Noise::Boost => Color::srgb(1.0, 0.4, 0.12),
        Noise::Shock => Color::srgb(0.85, 0.45, 1.0),
    }
}

/// Every shape in a row, one pixel after the other from the top left.
fn picture<const N: usize>(format: TextureFormat, pixel: impl Fn(f32) -> [u8; N]) -> Image {
    let (width, height) = (SIDE * Shape::ALL.len() as u32, SIDE);
    let place = |pixel: u32| (2.0 * (pixel as f32 + 0.5) / SIDE as f32 - 1.0) * EXTENT;
    let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let data = pixels.flat_map(|(x, y)| {
        let shape = Shape::ALL[(x / SIDE) as usize];
        pixel(shape.distance(Vec2::new(place(x % SIDE), -place(y))))
    });
    Image::new(
        Extent3d {
            width,
            height,
            ..default()
        },
        TextureDimension::D2,
        data.collect(),
        format,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Distances from -1 to 1, which stay sharp at any size.
fn distances() -> Image {
    picture(TextureFormat::R8Unorm, |away| {
        [((away * 0.5 + 0.5) * 255.0).round() as u8]
    })
}

/// White shapes with a dark edge, for the interface.
fn stickers() -> Image {
    let pixel = 2.0 * EXTENT / SIDE as f32;
    let inside = move |away: f32| (0.5 - away / pixel).clamp(0.0, 1.0);
    picture(TextureFormat::Rgba8UnormSrgb, move |away| {
        INK.mix(&Color::WHITE, inside(away + RIM))
            .with_alpha(inside(away))
            .to_srgba()
            .to_u8_array()
    })
}

/// What the markers at the edge of a view are cut from.
#[derive(Resource)]
pub(super) struct Stickers(pub(super) Handle<Image>);

#[derive(AsBindGroup, Asset, Clone, TypePath)]
struct Paint {
    #[storage(0, read_only, visibility(vertex))]
    dots: Handle<ShaderBuffer>,
    /// The bit of the view that this is drawn for.
    #[uniform(1, visibility(vertex))]
    view: u32,
    #[texture(2)]
    #[sampler(3)]
    distances: Handle<Image>,
}

impl Material for Paint {
    fn vertex_shader() -> ShaderRef {
        "embedded://game/seen_sounds/dots.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://game/seen_sounds/dots.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// The dots of one view.
#[derive(Component)]
pub(crate) struct Sheet {
    rank: usize,
}

#[derive(Resource)]
struct Dots(Handle<ShaderBuffer>);

/// A square for each dot. Its corners hold which one it is in place of a depth.
fn squares() -> Mesh {
    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let vertices = (0..ROOM).flat_map(|dot| corners.map(|[x, y]| [x, y, dot as f32]));
    let indices =
        (0..ROOM as u16).flat_map(|dot| [0, 1, 2, 0, 2, 3].map(|corner| 4 * dot + corner));
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices.collect::<Vec<_>>())
    .with_inserted_indices(Indices::U16(indices.collect()))
}

const _: () = assert!(4 * ROOM <= u16::MAX as usize);

/// The sheets are there from the start, so that the camera that rehearses a race draws one.
fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut paints: ResMut<Assets<Paint>>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let empty = vec![[0_u32; WORDS]; ROOM];
    let dots = buffers.add(ShaderBuffer::new(empty, RenderAssetUsages::default()));
    let (mesh, distances) = (meshes.add(squares()), images.add(distances()));
    for rank in 0..GRID_PLACES {
        commands.spawn((
            Sheet { rank },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(paints.add(Paint {
                dots: dots.clone(),
                view: 1 << rank,
                distances: distances.clone(),
            })),
            RenderLayers::layer(layer_of(rank)),
            NoFrustumCulling,
        ));
    }
    commands.insert_resource(Dots(dots));
    commands.insert_resource(Stickers(images.add(stickers())));
}

fn words(dot: &Dot, now: f32, shapes: SoundShapes) -> [u32; WORDS] {
    let at = dot.at + dot.face * LIFT;
    let color = color(dot.noise).to_linear();
    let shape = Shape::of(dot.noise, shapes) as u32;
    let mut words = [0; WORDS];
    let numbers = [
        at.x,
        at.y,
        at.z,
        dot.size,
        dot.face.x,
        dot.face.y,
        dot.face.z,
        0.0,
        color.red,
        color.green,
        color.blue,
        dot.strength(now),
    ];
    for (word, number) in iter::zip(&mut words, numbers) {
        *word = number.to_bits();
    }
    // As in dots.wesl.
    words[7] = dot.views | shape << 16;
    words
}

fn draw(
    cloud: Option<Res<Cloud>>,
    settings: Res<Settings>,
    fixed: Res<Time<Fixed>>,
    dots: Res<Dots>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut sheets: Query<(&Sheet, &mut Visibility)>,
) {
    let shown = cloud.as_ref().map(|cloud| &cloud.dots);
    let views = shown
        .into_iter()
        .flatten()
        .fold(0, |all, dot| all | dot.views);
    for (sheet, mut visibility) in &mut sheets {
        visibility.set_if_neq(if views & (1 << sheet.rank) != 0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let Some(cloud) = cloud.filter(|_| views != 0) else {
        return;
    };
    let Some(mut buffer) = buffers.get_mut(&dots.0) else {
        return;
    };
    let Some(places) = buffer.cast_slice_mut::<[u32; WORDS]>() else {
        return;
    };
    let now = cloud.now as f32 + fixed.overstep_fraction();
    let alive = cloud
        .dots
        .iter()
        .map(|dot| words(dot, now, settings.sound_shapes));
    for (place, words) in places.iter_mut().zip(alive.chain(iter::repeat([0; WORDS]))) {
        *place = words;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use bevy::core_pipeline::tonemapping::Tonemapping;
    use bevy::math::vec2;
    use sound::Space;

    use super::super::tests::driving;
    use super::*;
    use crate::direct::tests::{SIDE as PICTURE, develop, studio};
    use crate::engine;

    /// What the view of this rank shows of a dot that only the first one has.
    fn seen_from(rank: usize) -> [Color; 2] {
        let mut app = studio(engine::plugins());
        app.init_resource::<Settings>();
        plugin(&mut app);
        app.finish();
        app.cleanup();
        let mut cloud = Cloud::new(Space::default());
        cloud.dots.push_back(Dot {
            at: Vec3::ZERO,
            face: Vec3::Z,
            size: 0.6,
            noise: Noise::Drift,
            views: 1,
            born: 0,
        });
        app.insert_resource(cloud).insert_resource(driving());
        app.world_mut().spawn((
            Camera3d::default(),
            Tonemapping::None,
            RenderLayers::layer(layer_of(rank)),
            Transform::from_xyz(0.0, 0.0, 2.0),
        ));
        let shot = develop(&mut app);
        [PICTURE / 2, 2].map(|at| {
            let first = ((at * PICTURE + at) * 4) as usize;
            // As the window has them.
            let [blue, green, red] = [0, 1, 2].map(|part| shot.pixels[first + part]);
            Color::srgb_u8(red, green, blue)
        })
    }

    #[test]
    fn a_dot_shows_only_in_the_views_it_is_for() {
        let [middle, corner] = seen_from(0);
        let drift = color(Noise::Drift).to_srgba();
        let away = middle.to_srgba().to_vec3().distance(drift.to_vec3());
        assert!(away < 0.02, "{middle:?}");
        assert_ne!(middle, corner);
        let [middle, other] = seen_from(1);
        assert_eq!([middle, other], [corner; 2]);
    }

    #[test]
    fn shapes_are_as_large_as_a_dot() {
        for shape in Shape::ALL {
            assert!(shape.distance(Vec2::ZERO) < -0.3, "{shape:?}");
            for turn in 0..64 {
                let way = Vec2::from_angle(turn as f32 / 64.0 * std::f32::consts::TAU);
                assert!(shape.distance(way * EXTENT) > 0.0, "{shape:?} {way}");
            }
        }
        let top = |shape: Shape| shape.distance(vec2(0.0, 0.9));
        assert!(Shape::ALL.map(top).iter().all(|away| *away < 0.0));
        let corner = vec2(0.68, 0.68);
        assert!(Shape::Round.distance(corner) < 0.0);
        assert!(Shape::Diamond.distance(corner) > 0.0 && Shape::Cross.distance(corner) > 0.0);
        let [below, beside] = [vec2(0.0, -0.8), vec2(0.8, 0.0)];
        assert!(Shape::Triangle.distance(below) > 0.0 && Shape::Triangle.distance(beside) > 0.0);
        assert!(Shape::Triangle.distance(vec2(-0.8, -0.5)) < 0.0);
        assert!(Shape::Cross.distance(beside) < 0.0 && Shape::Cross.distance(below) < 0.0);
    }

    #[test]
    fn colour_blind_players_get_a_shape_for_each_sound() {
        let noises = [Noise::Engine, Noise::Drift, Noise::Boost, Noise::Shock];
        let shapes = |shapes| noises.map(|noise| Shape::of(noise, shapes));
        assert_eq!(shapes(SoundShapes::OnePerSound), Shape::ALL);
        assert_eq!(shapes(SoundShapes::Round), [Shape::Round; 4]);
    }

    #[test]
    fn pictures_hold_each_shape_in_its_part() {
        let (distances, stickers) = (distances(), stickers());
        for shape in Shape::ALL {
            let part = shape.rect();
            let pixel = |image: &Image, at: Vec2| {
                let at = part.min + (at / EXTENT * vec2(0.5, -0.5) + 0.5) * part.size();
                image.pixel_bytes(at.as_uvec2().extend(0)).unwrap().to_vec()
            };
            assert_eq!(pixel(&stickers, Vec2::ZERO), [255; 4]);
            assert_eq!(pixel(&stickers, vec2(1.15, 1.15))[3], 0);
            for at in [Vec2::ZERO, vec2(0.5, 0.7), vec2(0.0, -0.8), vec2(-0.7, 0.2)] {
                let found = f32::from(pixel(&distances, at)[0]) / 255.0 * 2.0 - 1.0;
                assert!((found - shape.distance(at)).abs() < 0.05, "{shape:?} {at}");
            }
        }
        let rim = SIDE / 2 + 1;
        let edge = stickers.pixel_bytes(UVec3::new(rim, 6, 0)).unwrap();
        let ink = INK.to_srgba().to_u8_array();
        assert!(edge[0].abs_diff(ink[0]) < 8 && edge[3] == 255, "{edge:?}");
    }
}
