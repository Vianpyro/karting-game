//! What everything lit by the sun is made of, and the shadows, drawn once for all the views.

use std::ops::RangeInclusive;

use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::core_pipeline::schedule::camera_driver;
use bevy::ecs::system::lifetimeless::SRes;
use bevy::ecs::system::{SystemParam, SystemParamItem};
use bevy::image::{ImageCompareFunction, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::USizeVec2;
use bevy::mesh::{MeshVertexBufferLayoutRef, VertexAttributeValues};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::mesh::{RenderMesh, RenderMeshBufferInfo};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{
    sampler, texture_2d_array, texture_depth_2d, uniform_buffer_sized,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderGraphSystems};
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::texture::GpuImage;
use bevy::render::{Extract, ExtractSchedule, GpuResourceAppExt, RenderApp, RenderStartup};
use bevy::shader::{ShaderRef, load_shader_library};

use track::GRID_PLACES;

use crate::ambience::Ambience;
use crate::headlights::Reach;
use crate::particles::Particles;
use crate::settings::Look;
use crate::tiles::tiles;

const MAP: TextureFormat = TextureFormat::Depth16Unorm;
/// Every graphics card can do this much.
const LARGEST: f32 = 8192.0;
/// In pixels for each metre.
const FINEST: f32 = 80.0;
/// Half the side of the box around a kart, from its middle.
pub(crate) const KART_REACH: f32 = 2.0;
/// The middle of that box, in the kart.
pub(crate) const KART_MIDDLE: Vec3 = Vec3::new(0.0, 0.95, 0.0);
const KART_PIXELS: u32 = 312;
/// In pixels of the map, as Bevy does.
const NORMAL_OFFSET: f32 = 1.8;
/// Further from the box of a kart than any lookup.
const MARGIN: f32 = 0.2;
/// As in sun.wesl.
const CELLS: usize = 64;
const MATRIX: usize = 16;
/// Words before what moves in the `Sun` of sun.wesl.
const HEAD: usize = 2 * MATRIX + 4 + 6 * 4;
/// Which of them says what the headlights light up.
const HEADLIGHTS: usize = 2 * MATRIX + 4 + 3;
/// Where the headlights of a kart are, in its model.
const BEAM_FROM: Vec3 = Vec3::new(0.0, 0.5, -1.2);
/// How much they go down for each metre.
const BEAM_DROP: f32 = 0.05;
/// How far they reach, and how much they widen for each metre. As in toy.wesl.
const BEAM_REACH: f32 = 18.0;
const BEAM_START: f32 = 0.25;
const BEAM_SPREAD: f32 = 0.5;

/// From the middle of a kart to a camera that sees it whole, through a sieve too. As in toy.wesl.
pub(crate) const WHOLE: f32 = 3.5;

/// A kart in this frame.
pub struct Placed<'a> {
    pub at: &'a Transform,
    pub ambience: Ambience,
    pub glow: f32,
    /// The share of its pixels that a sieve leaves, seen from afar.
    pub cover: f32,
}

impl<'a> Placed<'a> {
    /// Solid, without anything around it.
    pub fn in_the_open(at: &'a Transform) -> Self {
        Self {
            at,
            ambience: Ambience::OPEN,
            glow: 0.0,
            cover: 1.0,
        }
    }
}

pub fn plugin(app: &mut App) {
    load_shader_library!(app, "sun.wesl");
    embedded_asset!(app, "casters.wesl");
    embedded_asset!(app, "toy.wesl");
    app.add_plugins(MaterialPlugin::<Toy>::default());
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .init_gpu_resource::<SpecializedMeshPipelines<Casters>>()
            .add_systems(RenderStartup, prepare)
            .add_systems(ExtractSchedule, extract)
            .add_systems(
                RenderGraph,
                cast.in_set(RenderGraphSystems::Render)
                    .before(camera_driver),
            );
    }
}

/// The light of a race, before the picture is developed.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    /// Where the sun is, or the moon.
    pub from: Vec3,
    pub sun: Vec3,
    pub sky: Vec3,
    /// What the floor sends back.
    pub ground: Vec3,
    pub lamps: Vec3,
    pub beams: Vec3,
}

/// What a drawing of the toys leaves on the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Writes {
    Depth,
    Colors(Look),
    /// Only some pixels of a kart, as [`Placed::cover`] and the distance of the camera tell.
    Sieve(Look),
}

/// Lit by the sun and by what [`Ambience`] tells. The colour of a vertex holds the number of its
/// material in place of the opacity.
#[derive(Asset, Clone, TypePath)]
pub struct Toy {
    writes: Writes,
    sun: Handle<ShaderBuffer>,
    scenery_map: Handle<Image>,
    kart_map: Handle<Image>,
    grains: Handle<Image>,
}

impl Toy {
    pub(crate) fn is_only_depth(&self) -> bool {
        self.writes == Writes::Depth
    }
}

/// Written by hand because the derive only knows a [`ShaderBuffer`] as storage, much slower to read
/// for each pixel than a uniform on NVIDIA cards.
impl AsBindGroup for Toy {
    type Data = Writes;
    type Param = (
        SRes<RenderAssets<GpuShaderBuffer>>,
        SRes<RenderAssets<GpuImage>>,
    );

    fn label() -> &'static str {
        "toy"
    }

    fn bind_group_data(&self) -> Writes {
        self.writes
    }

    fn build_bind_group(
        &self,
        _: &BindGroupLayout,
        _: &RenderDevice,
        (buffers, images): &mut SystemParamItem<'_, '_, Self::Param>,
        _: bool,
        output: &mut BindGroupBuilder,
    ) -> Result<(), AsBindGroupError> {
        let (Some(_), Some(scenery), Some(kart), Some(grains)) = (
            buffers.get(&self.sun),
            images.get(&self.scenery_map),
            images.get(&self.kart_map),
            images.get(&self.grains),
        ) else {
            return Err(AsBindGroupError::RetryNextUpdate);
        };
        let picture = |shape, image: &GpuImage| {
            UnpreparedBindingResource::TextureView(shape, image.texture_view.clone())
        };
        let map = |image| picture(TextureViewDimension::D2, image);
        let sampler = |kind, image: &GpuImage| {
            UnpreparedBindingResource::Sampler(kind, image.sampler.clone())
        };
        output.extend([
            (0, UnpreparedBindingResource::ShaderBuffer(self.sun.clone())),
            (1, map(scenery)),
            (2, map(kart)),
            (3, sampler(SamplerBindingType::Comparison, kart)),
            (4, picture(TextureViewDimension::D2Array, grains)),
            (5, sampler(SamplerBindingType::Filtering, grains)),
        ]);
        Ok(())
    }

    fn bind_group_layout_entries(_: &RenderDevice, _: bool) -> Vec<BindGroupLayoutEntry> {
        BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer_sized(false, None),
                texture_depth_2d(),
                texture_depth_2d(),
                sampler(SamplerBindingType::Comparison),
                texture_2d_array(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
            ),
        )
        .to_vec()
    }
}

impl Material for Toy {
    fn fragment_shader() -> ShaderRef {
        "embedded://game/toy.wesl".into()
    }

    /// The masked objects are drawn before the opaque ones.
    fn alpha_mode(&self) -> AlphaMode {
        match self.writes {
            Writes::Depth | Writes::Sieve(_) => AlphaMode::Mask(0.5),
            Writes::Colors(_) => AlphaMode::Opaque,
        }
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let look = |look| match look {
            Look::Workshop => None,
            Look::Night => Some("NIGHT"),
            Look::Flat => Some("FLAT"),
        };
        let writes = match key.bind_group_data {
            Writes::Depth => [Some("DEPTH"), None],
            Writes::Colors(colors) => [look(colors), None],
            Writes::Sieve(colors) => [look(colors), Some("SIEVE")],
        };
        if let Some(fragment) = &mut descriptor.fragment {
            fragment
                .shader_defs
                .extend(writes.into_iter().flatten().map(Into::into));
            if key.bind_group_data == Writes::Depth {
                for target in fragment.targets.iter_mut().flatten() {
                    target.write_mask = ColorWrites::empty();
                }
            }
        }
        // The road is seen from below too.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// What casts shadows, and how the sun sees it. Needs neither the game nor the graphics card, so
/// that it can be worked out beside them.
pub struct Casts {
    look: Look,
    light: Light,
    sun_from_world: Mat4,
    /// The corners of the scenery, seen from the sun.
    low: Vec3,
    high: Vec3,
    /// In tiles.
    scenery: Vec<Mesh>,
    reliefs: Vec<Mesh>,
    karts: Vec<Mesh>,
}

impl Casts {
    /// `scenery` is placed in the world, and `karts` are around their origins.
    pub fn new(look: Look, light: Light, scenery: Mesh, karts: Vec<Mesh>) -> Self {
        let sun_from_world = Mat4::from_quat(
            Transform::default()
                .looking_to(-light.from, Vec3::Y)
                .rotation
                .inverse(),
        );
        let (low, high) = bounds(&scenery, sun_from_world);
        let scenery = tiles(&scenery);
        Self {
            look,
            light,
            sun_from_world,
            low,
            high,
            reliefs: scenery.iter().map(relief).collect(),
            scenery,
            karts: karts
                .into_iter()
                .map(|kart| relief(&kart).translated_by(-KART_MIDDLE))
                .collect(),
        }
    }
}

/// What casts the shadows of a race, on the graphics card.
#[derive(Clone, Resource)]
pub struct Shadows {
    look: Look,
    toy: Toy,
    sun_from_world: Mat4,
    map_from_sun: Mat4,
    scenery: Vec<Handle<Mesh>>,
    /// The scenery without anything but its shape.
    reliefs: Vec<Handle<Mesh>>,
    shapes: Vec<Handle<Mesh>>,
    /// Which of them cast a shadow, in the order of the places of the grid.
    seated: Vec<usize>,
}

impl Shadows {
    /// No kart casts a shadow until [`Self::seat`]. `keep` puts a shape where the graphics card
    /// finds it.
    pub fn new(
        casts: Casts,
        grains: Handle<Image>,
        mut keep: impl FnMut(Mesh) -> Handle<Mesh>,
        images: &mut Assets<Image>,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> Self {
        let Casts {
            look,
            light,
            sun_from_world,
            low,
            high,
            scenery,
            reliefs,
            karts,
        } = casts;
        let size = high - low;
        let fineness = (LARGEST / size.max_element()).min(FINEST);
        let pixels = (size.truncate() * fineness)
            .ceil()
            .max(Vec2::ONE)
            .as_uvec2();
        // The depth grows away from the sun, and the rows of a picture go down.
        let map_from_sun = Mat4::from_scale(Vec3::new(1.0, -1.0, -1.0) / size)
            * Mat4::from_translation(-Vec3::new(low.x, high.y, high.z));
        let offsets = [
            NORMAL_OFFSET / fineness,
            NORMAL_OFFSET * 2.0 * KART_REACH / KART_PIXELS as f32,
            KART_REACH,
            GRID_PLACES as f32,
        ];
        let mut data = Vec::with_capacity(HEAD + 2 * MATRIX * GRID_PLACES + CELLS * CELLS);
        data.extend(words(sun_from_world));
        data.extend(words(map_from_sun * sun_from_world));
        data.extend(offsets.map(f32::to_bits));
        let row = |color: Vec3, last: f32| color.extend(last).to_array();
        let lights = [
            row(light.from.normalize_or(Vec3::Y), 0.0),
            row(light.sun, 0.0),
            row(light.sky, 0.0),
            row(light.ground, 0.0),
            row(light.lamps, 0.0),
            row(light.beams, 0.0),
        ];
        data.extend(lights.as_flattened().iter().map(|part| part.to_bits()));
        data.resize(data.capacity(), 0);
        let mut sun = ShaderBuffer::from(data);
        sun.buffer_usage = BufferUsages::UNIFORM | BufferUsages::COPY_DST;

        let karts_map = UVec2::new(KART_PIXELS * GRID_PLACES as u32, KART_PIXELS);
        Self {
            look,
            toy: Toy {
                writes: Writes::Colors(look),
                grains,
                sun: buffers.add(sun),
                scenery_map: images.add(map(pixels)),
                kart_map: images.add(map(karts_map)),
            },
            sun_from_world,
            map_from_sun,
            scenery: scenery.into_iter().map(&mut keep).collect(),
            reliefs: reliefs.into_iter().map(&mut keep).collect(),
            shapes: karts.into_iter().map(keep).collect(),
            seated: Vec::new(),
        }
    }

    pub(crate) fn sun(&self) -> &Handle<ShaderBuffer> {
        &self.toy.sun
    }

    pub(crate) fn seated(&self) -> &[usize] {
        &self.seated
    }

    /// Which karts cast a shadow from now on, by their number in the [`Casts`].
    pub fn seat(&mut self, karts: impl IntoIterator<Item = usize>) {
        self.seated = karts.into_iter().take(GRID_PLACES).collect();
    }

    pub fn toy(&self) -> Toy {
        self.toy.clone()
    }

    /// For the karts that are seen through.
    pub(crate) fn sieve(&self) -> Toy {
        Toy {
            writes: Writes::Sieve(self.look),
            ..self.toy()
        }
    }

    /// For smoke and sparks. `billows` comes from [`crate::particles::billows`].
    pub(crate) fn particles(&self, billows: Handle<Image>) -> Particles {
        Particles {
            look: self.look,
            sun: self.toy.sun.clone(),
            scenery_map: self.toy.scenery_map.clone(),
            billows,
        }
    }

    /// The scenery, whose depth is drawn first so that no hidden surface is lit.
    pub fn scenery(&self, toys: &mut Assets<Toy>) -> impl Iterator<Item = impl Bundle> {
        let depth = Toy {
            writes: Writes::Depth,
            ..self.toy()
        };
        let [color, depth] = [self.toy(), depth].map(|toy| MeshMaterial3d(toys.add(toy)));
        self.scenery
            .iter()
            .zip(&self.reliefs)
            .map(move |(tile, relief)| {
                let relief = (Mesh3d(relief.clone()), depth.clone());
                (Mesh3d(tile.clone()), color.clone(), children![relief])
            })
    }

    /// Tells the graphics card about the karts, in the order of their places.
    pub fn place<'a>(
        &self,
        karts: impl Iterator<Item = Placed<'a>>,
        headlights: Reach,
        buffers: &mut Assets<ShaderBuffer>,
    ) {
        let Some(mut buffer) = buffers.get_mut(&self.toy.sun) else {
            return;
        };
        let Some(data) = buffer.cast_slice_mut::<u32>() else {
            return;
        };
        data[HEADLIGHTS] = (headlights as u8 as f32).to_bits();
        let (places, rest) = data[HEAD..].split_at_mut(MATRIX * GRID_PLACES);
        let (beams, cells) = rest.split_at_mut(MATRIX * GRID_PLACES);
        cells.fill(0);
        let places = places.as_chunks_mut::<MATRIX>().0.iter_mut();
        let beams = beams.as_chunks_mut::<MATRIX>().0.iter_mut();
        for (index, ((place, beam), kart)) in places.zip(beams).zip(karts).enumerate() {
            let sun_from_kart = self.sun_from_world * kart.at.to_matrix();
            let sun_from_middle = sun_from_kart * Mat4::from_translation(KART_MIDDLE);
            *place = words(sun_from_middle);
            // The last row of a place is of no use otherwise.
            place[3] = kart.ambience.open.to_bits();
            place[7] = kart.ambience.lamps.to_bits();
            place[11] = kart.glow.to_bits();
            place[15] = kart.cover.to_bits();
            let mut touch = |row: usize, columns: RangeInclusive<usize>, bit: usize| {
                for cell in &mut cells[row * CELLS..][columns] {
                    *cell |= 1 << bit;
                }
            };
            let middle = sun_from_middle.w_axis.truncate();
            let [low, high] = touched(self.map_from_sun, middle, KART_REACH + MARGIN);
            for row in low.y..=high.y {
                touch(row, low.x..=high.x, index);
            }
            if headlights != Reach::Nothing {
                *beam = words(beam_from_world(kart.at));
                for (row, columns) in lit_rows(self.map_from_sun * sun_from_kart) {
                    touch(row, columns, GRID_PLACES + index);
                }
            }
        }
    }
}

/// The first and the last cell that a box touches. What is off the map counts in the
/// cells at its edge.
fn touched(map_from_sun: Mat4, middle: Vec3, reach: f32) -> [USizeVec2; 2] {
    [-1.0, 1.0].map(|side| {
        // The rows of the map go down.
        let corner = middle + Vec3::new(side, -side, 0.0) * reach;
        let at = map_from_sun.transform_point3(corner).truncate();
        (at * CELLS as f32)
            .clamp(Vec2::ZERO, Vec2::splat(CELLS as f32 - 1.0))
            .as_usizevec2()
    })
}

/// Its rows tell how far a point is to the side of the beam, above its middle and ahead of the
/// headlights. The last one is where they are.
fn beam_from_world(kart: &Transform) -> Mat4 {
    let from = kart.transform_point(BEAM_FROM);
    let row = |way: Vec3| way.extend(-way.dot(from));
    let ahead = *kart.forward();
    Mat4::from_cols(
        row(*kart.right()),
        row(*kart.up() + ahead * BEAM_DROP),
        row(ahead),
        from.extend(1.0),
    )
}

/// The rows of cells that the headlights of a kart may light up, with the columns in each. What is
/// off the map counts in the cells at its edge.
fn lit_rows(map_from_kart: Mat4) -> impl Iterator<Item = (usize, RangeInclusive<usize>)> {
    // Where the sides of the beam would meet, then its far corners.
    let along = [-BEAM_START / BEAM_SPREAD, BEAM_REACH];
    let [tip, end] = along.map(|along| BEAM_FROM + along * Vec3::new(0.0, -BEAM_DROP, -1.0));
    let half = Vec3::splat(BEAM_START + BEAM_SPREAD * BEAM_REACH);
    let far = Transform::from_translation(end).with_scale(half);
    let [a, b, c, d] = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        .map(|(x, y)| far.transform_point(Vec3::new(x, y, 0.0)));
    let points =
        [tip, a, b, c, d].map(|at| map_from_kart.transform_point3(at).truncate() * CELLS as f32);
    let last = CELLS as f32 - 1.0;
    let cell = move |at: f32| at.clamp(0.0, last) as usize;
    let rows = points.iter().map(|at| at.y);
    let first = cell(rows.clone().fold(f32::INFINITY, f32::min));
    let end = cell(rows.fold(f32::NEG_INFINITY, f32::max));
    (first..=end).filter_map(move |row| {
        let [top, bottom] = [row, row + 1].map(|edge| match edge {
            0 => f32::NEG_INFINITY,
            CELLS => f32::INFINITY,
            _ => edge as f32,
        });
        let sides = (0..points.len()).flat_map(|i| (0..i).map(move |j| (i, j)));
        let (low, high) = sides
            .flat_map(|(i, j)| {
                let (from, to) = (points[i], points[j]);
                [top, bottom].map(|edge| {
                    let at = edge.clamp(from.y.min(to.y), from.y.max(to.y));
                    let part = (at - from.y) / (to.y - from.y);
                    // Other sides pass by both ends of a level one.
                    from + (to - from) * if part.is_finite() { part } else { 0.0 }
                })
            })
            .filter(|at| (top - 1e-3..=bottom + 1e-3).contains(&at.y))
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), at| {
                (low.min(at.x), high.max(at.x))
            });
        (low <= high).then(|| (row, cell(low)..=cell(high)))
    })
}

fn words(matrix: Mat4) -> [u32; MATRIX] {
    matrix.to_cols_array().map(f32::to_bits)
}

pub(crate) fn positions(mesh: &Mesh) -> &[[f32; 3]] {
    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(VertexAttributeValues::as_float3)
        .unwrap_or_default()
}

/// Only the places of the vertices, each once, which makes the depth quick to draw.
fn relief(mesh: &Mesh) -> Mesh {
    let mut relief = Mesh::new(mesh.primitive_topology(), RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions(mesh).to_vec());
    if let Some(indices) = mesh.indices() {
        relief.insert_indices(indices.clone());
        relief.duplicate_vertices();
    }
    if let Err(error) = relief.merge_duplicate_vertices() {
        warn!("a shadow keeps its double vertices: {error}");
    }
    relief
}

fn bounds(mesh: &Mesh, seen: Mat4) -> (Vec3, Vec3) {
    let points = positions(mesh)
        .iter()
        .map(|at| seen.transform_point3(Vec3::from_array(*at)));
    points
        .map(|at| (at - Vec3::ONE, at + Vec3::ONE))
        .reduce(|(low, high), (a, b)| (low.min(a), high.max(b)))
        .unwrap_or((Vec3::NEG_ONE, Vec3::ONE))
}

fn map(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(1, 1, MAP, None);
    image.data = None;
    image.copy_on_resize = false;
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image.texture_descriptor.size = Extent3d {
        width: size.x,
        height: size.y,
        depth_or_array_layers: 1,
    };
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        compare: Some(ImageCompareFunction::LessEqual),
        ..default()
    });
    image
}

fn extract(mut commands: Commands, shadows: Extract<Option<Res<Shadows>>>) {
    match &*shadows {
        Some(shadows) => commands.insert_resource(Shadows::clone(shadows)),
        None => commands.remove_resource::<Shadows>(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Caster {
    Scenery,
    Kart,
}

#[derive(Resource)]
struct Casters {
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
}

fn prepare(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Casters {
        layout: BindGroupLayoutDescriptor::new(
            "sun",
            &BindGroupLayoutEntries::single(
                ShaderStages::VERTEX,
                uniform_buffer_sized(false, None),
            ),
        ),
        shader: load_embedded_asset!(assets.as_ref(), "casters.wesl"),
    });
}

impl SpecializedMeshPipeline for Casters {
    type Key = Caster;

    fn specialize(
        &self,
        caster: Caster,
        layout: &MeshVertexBufferLayoutRef,
    ) -> Result<RenderPipelineDescriptor, SpecializedMeshPipelineError> {
        let position = Mesh::ATTRIBUTE_POSITION.at_shader_location(0);
        let entry = match caster {
            Caster::Scenery => "scenery",
            Caster::Kart => "kart",
        };
        Ok(RenderPipelineDescriptor {
            label: Some("shadows".into()),
            layout: vec![self.layout.clone()],
            immediate_size: 0,
            vertex: VertexState {
                shader: self.shader.clone(),
                entry_point: Some(entry.into()),
                buffers: vec![layout.0.get_layout(&[position])?],
                ..default()
            },
            primitive: default(),
            depth_stencil: Some(DepthStencilState {
                format: MAP,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: default(),
                bias: default(),
            }),
            multisample: default(),
            fragment: None,
            zero_initialize_workgroup_memory: false,
        })
    }
}

/// What the graphics card holds already.
#[derive(SystemParam)]
struct Loaded<'w> {
    meshes: Res<'w, RenderAssets<RenderMesh>>,
    allocator: Res<'w, MeshAllocator>,
    maps: Res<'w, RenderAssets<GpuImage>>,
    buffers: Res<'w, RenderAssets<GpuShaderBuffer>>,
}

/// Draws the karts in every frame, and the scenery until it is done once.
fn cast(
    mut context: RenderContext,
    shadows: Option<Res<Shadows>>,
    casters: Res<Casters>,
    mut pipelines: ResMut<SpecializedMeshPipelines<Casters>>,
    cache: Res<PipelineCache>,
    loaded: Loaded,
    mut done: Local<Option<AssetId<Image>>>,
) {
    let Some(shadows) = shadows else { return };
    let Some(sun) = loaded.buffers.get(&shadows.toy.sun) else {
        return;
    };
    let sun = context.render_device().create_bind_group(
        "sun",
        &cache.get_bind_group_layout(&casters.layout),
        &BindGroupEntries::single(sun.buffer.as_entire_binding()),
    );
    let recorder = context.diagnostic_recorder();
    let toy = &shadows.toy;
    let scenery: Vec<_> = shadows.scenery.iter().collect();
    let seated = shadows.seated.iter();
    let karts: Vec<_> = seated
        .filter_map(|kart| shadows.shapes.get(*kart))
        .collect();
    for (caster, shapes, map) in [
        (Caster::Scenery, scenery, &toy.scenery_map),
        (Caster::Kart, karts, &toy.kart_map),
    ] {
        if shapes.is_empty() {
            continue;
        }
        if caster == Caster::Scenery && *done == Some(map.id()) {
            continue;
        }
        let Some(view) = loaded.maps.get(map).map(|map| &map.texture_view) else {
            continue;
        };
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("shadows"),
            color_attachments: &[],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(1.0),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let span = recorder
            .as_deref()
            .map(|recorder| recorder.pass_span(&mut pass, "shadows"));
        // The number of the instance tells a kart where it is.
        let mut draw = |(instance, mesh): (u32, &Handle<Mesh>)| {
            let shape = loaded.meshes.get(mesh)?;
            let RenderMeshBufferInfo::Indexed {
                count: indices,
                index_format,
            } = shape.buffer_info
            else {
                return None;
            };
            let pipeline = pipelines
                .specialize(&cache, &casters, caster, &shape.layout)
                .ok()?;
            let pipeline = cache.get_render_pipeline(pipeline)?;
            let vertex = loaded.allocator.mesh_vertex_slice(&mesh.id())?;
            let index = loaded.allocator.mesh_index_slice(&mesh.id())?;
            pass.set_render_pipeline(pipeline);
            pass.set_bind_group(0, &sun, &[]);
            pass.set_vertex_buffer(0, vertex.buffer.slice(..));
            pass.set_index_buffer(index.buffer.slice(..), index_format);
            let first = index.range.start;
            let base = vertex.range.start as i32;
            pass.draw_indexed(first..first + indices, base, instance..instance + 1);
            Some(())
        };
        let count = shapes.len();
        let drawn = (0..).zip(shapes).filter_map(&mut draw).count();
        if let Some(span) = span {
            span.end(&mut pass);
        }
        if caster == Caster::Scenery && drawn == count {
            *done = Some(map.id());
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::f32::consts::TAU;

    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::direct::tests::{SIDE, Shot, Way, compare, develop, shoot, studio};
    use crate::direct::{self, Direct};
    use crate::engine;
    use crate::matter::Matter;
    use crate::views::lens;

    const LIGHT: Light = Light {
        from: Vec3::Y,
        sun: Vec3::ONE,
        sky: Vec3::ONE,
        ground: Vec3::ONE,
        lamps: Vec3::ZERO,
        beams: Vec3::ONE,
    };

    /// Two karts on white ground, seen from above. Both face the top of the picture.
    fn ground_under_two_karts(world: &mut World, look: Look, headlights: Reach) {
        let build = move |mut commands: Commands,
                          mut meshes: ResMut<Assets<Mesh>>,
                          mut toys: ResMut<Assets<Toy>>,
                          mut images: ResMut<Assets<Image>>,
                          mut buffers: ResMut<Assets<ShaderBuffer>>| {
            let mut ground = Mesh::from(Plane3d::default().mesh().size(20.0, 20.0));
            let count = ground.count_vertices();
            let felt = f32::from(Matter::Felt as u8);
            ground.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.6, 0.6, 0.6, felt]; count]);
            ground.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[1.0_f32, 0.0]; count]);
            let light = Light {
                from: Vec3::Y,
                sun: Vec3::splat(0.6),
                sky: Vec3::splat(0.1),
                ground: Vec3::splat(0.1),
                lamps: Vec3::ZERO,
                beams: Vec3::splat(20.0),
            };
            let karts = vec![Cuboid::from_length(1.0).into(); 2];
            let mut shadows = Shadows::new(
                Casts::new(look, light, ground, karts),
                images.add(smooth()),
                |mesh| meshes.add(mesh),
                &mut images,
                &mut buffers,
            );
            let karts = [(2.0, 1.0), (-2.0, -2.0)].map(|(x, z)| Transform::from_xyz(x, 0.5, z));
            shadows.place(
                karts.iter().map(Placed::in_the_open),
                headlights,
                &mut buffers,
            );
            shadows.seat(0..2);
            for tile in shadows.scenery(&mut toys) {
                commands.spawn(tile);
            }
            commands.spawn((
                lens(),
                Direct,
                Transform::from_xyz(0.0, 8.0, 0.0).looking_at(Vec3::ZERO, Vec3::NEG_Z),
            ));
            commands.insert_resource(shadows);
        };
        world.run_system_once(build).unwrap();
    }

    /// Materials without any grain.
    pub(crate) fn smooth() -> Image {
        Image {
            texture_view_descriptor: Some(TextureViewDescriptor {
                dimension: Some(TextureViewDimension::D2Array),
                ..default()
            }),
            ..Image::new(
                Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 2,
                },
                TextureDimension::D2,
                [128; 8].into(),
                TextureFormat::Rgba8Unorm,
                RenderAssetUsages::default(),
            )
        }
    }

    /// The green at a point of the ground.
    fn green(shot: &Shot, x: f32, z: f32) -> u8 {
        let metres = 8.0 * (1.05_f32 / 2.0).tan();
        let pixel = |at: f32| ((at / metres + 1.0) * SIDE as f32 / 2.0) as usize;
        shot.pixels[(pixel(z) * SIDE as usize + pixel(x)) * 4 + 1]
    }

    #[track_caller]
    fn check_shadows(scene: fn(&mut World)) {
        let shot = shoot(Way::Direct, scene);
        let lit = green(&shot, 2.0, -2.0);
        assert!(lit > 100, "{lit}");
        assert!(green(&shot, -2.0, 1.0).abs_diff(lit) < 4);
        for shadow in [green(&shot, 2.0, 1.0), green(&shot, -2.0, -2.0)] {
            assert!(shadow < lit / 3 * 2, "{shadow} beside {lit}");
        }
    }

    #[test]
    fn each_kart_darkens_the_ground_below_it() {
        check_shadows(|world| ground_under_two_karts(world, Look::Workshop, Reach::Nothing));
    }

    /// The share of a kart that is seen from this far above its middle, on the middle of the picture.
    fn seen_from(away: f32, cover: f32) -> f32 {
        let shot = shoot(Way::Direct, move |world| {
            let build = move |mut commands: Commands,
                              mut meshes: ResMut<Assets<Mesh>>,
                              mut toys: ResMut<Assets<Toy>>,
                              mut images: ResMut<Assets<Image>>,
                              mut buffers: ResMut<Assets<ShaderBuffer>>| {
                let mut kart = Mesh::from(Plane3d::default().mesh().size(40.0, 40.0));
                let count = kart.count_vertices();
                let bulb = f32::from(Matter::Bulb as u8);
                kart.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0, 1.0, 1.0, bulb]; count]);
                kart.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[1.0_f32, -1.0]; count]);
                let shadows = Shadows::new(
                    Casts::new(Look::Flat, LIGHT, kart.clone(), Vec::new()),
                    images.add(smooth()),
                    |mesh| meshes.add(mesh),
                    &mut images,
                    &mut buffers,
                );
                let at = Transform::from_translation(-KART_MIDDLE);
                let kart_there = Placed {
                    cover,
                    ..Placed::in_the_open(&at)
                };
                shadows.place([kart_there].into_iter(), Reach::Nothing, &mut buffers);
                commands.insert_resource(ClearColor(Color::BLACK));
                commands.spawn((
                    Mesh3d(meshes.add(kart)),
                    MeshMaterial3d(toys.add(shadows.sieve())),
                ));
                commands.spawn((
                    lens(),
                    Direct,
                    Transform::from_xyz(0.0, away, 0.0).looking_at(Vec3::ZERO, Vec3::NEG_Z),
                ));
                commands.insert_resource(shadows);
            };
            world.run_system_once(build).unwrap();
        });
        let greens = shot
            .pixels
            .chunks(4)
            .map(|pixel| f32::from(pixel[1]) / 255.0);
        greens.sum::<f32>() / (shot.pixels.len() / 4) as f32
    }

    #[test]
    fn a_kart_fades_as_the_camera_comes_closer() {
        let seen = [0.8, 1.5, 2.2, 2.9, WHOLE].map(|away| seen_from(away, 1.0));
        assert_eq!((seen[0], seen[4]), (0.0, 1.0), "{seen:?}");
        assert!(seen.is_sorted_by(|a, b| a < b), "{seen:?}");
        let waits = seen_from(WHOLE, 0.5);
        assert!((waits - 0.5).abs() < 0.01, "{waits}");
    }

    #[test]
    fn plain_colours_keep_the_shadows() {
        check_shadows(|world| ground_under_two_karts(world, Look::Flat, Reach::Nothing));
    }

    #[test]
    fn the_shadows_of_the_scenery_are_drawn_once() {
        let mut app = studio(engine::plugins());
        app.add_plugins((plugin, direct::plugin));
        app.finish();
        app.cleanup();
        ground_under_two_karts(app.world_mut(), Look::Flat, Reach::Nothing);
        let before = develop(&mut app);

        let world = app.world_mut();
        let roof = Mesh::from(Plane3d::default().mesh().size(20.0, 20.0));
        let roof = roof.translated_by(Vec3::Y / 2.0);
        let roof = world.resource_mut::<Assets<Mesh>>().add(roof);
        world.resource_mut::<Shadows>().scenery = vec![roof];
        compare(&develop(&mut app), &before);
    }

    #[test]
    fn headlights_light_the_road_ahead_at_night() {
        let scene = |world: &mut World| ground_under_two_karts(world, Look::Night, Reach::Road);
        let dark = |world: &mut World| ground_under_two_karts(world, Look::Night, Reach::Nothing);
        let (lit, dark) = (shoot(Way::Direct, scene), shoot(Way::Direct, dark));
        let gain = |x, z| green(&lit, x, z).saturating_sub(green(&dark, x, z));
        assert!(gain(2.0, -2.5) > 20, "{}", gain(2.0, -2.5));
        assert_eq!(gain(2.0, 3.0), 0, "nothing shines behind a kart");
    }

    #[test]
    fn each_kart_marks_its_own_cells() {
        let mut buffers = Assets::<ShaderBuffer>::default();
        let shadows = Shadows::new(
            Casts::new(
                Look::Night,
                LIGHT,
                Plane3d::default().mesh().size(30.0, 30.0).into(),
                Vec::new(),
            ),
            Handle::default(),
            |_| Handle::default(),
            &mut Assets::default(),
            &mut buffers,
        );
        let karts = [(6.0, 5.0), (-4.0, 1.0)].map(|(x, z)| Transform::from_xyz(x, 0.5, z));
        shadows.place(
            karts.iter().map(Placed::in_the_open),
            Reach::Road,
            &mut buffers,
        );

        let mut buffer = buffers.get_mut(&shadows.toy.sun).unwrap();
        let data = buffer.cast_slice_mut::<u32>().unwrap();
        let cells = &data[HEAD + 2 * MATRIX * GRID_PLACES..];
        for (index, kart) in karts.iter().enumerate() {
            let sun_from_kart = shadows.sun_from_world * kart.to_matrix();
            let middle = sun_from_kart.transform_point3(KART_MIDDLE);
            let [low, high] = touched(shadows.map_from_sun, middle, KART_REACH + MARGIN);
            let lit: Vec<_> = lit_rows(shadows.map_from_sun * sun_from_kart).collect();
            for (n, cell) in cells.iter().enumerate() {
                let at = USizeVec2::new(n % CELLS, n / CELLS);
                let is_near = at.cmpge(low).all() && at.cmple(high).all();
                assert_eq!(cell >> index & 1 == 1, is_near, "kart {index} at {at}");
                let is_lit = lit
                    .iter()
                    .any(|(row, columns)| *row == at.y && columns.contains(&at.x));
                let bit = GRID_PLACES + index;
                assert_eq!(cell >> bit & 1 == 1, is_lit, "headlights {index} at {at}");
            }
        }
    }

    #[test]
    fn a_kart_touches_the_cells_around_it() {
        // Half a metre for each cell.
        let size = CELLS as f32 / 2.0;
        let map = Mat4::from_scale(Vec3::new(1.0, -1.0, -1.0) / size)
            * Mat4::from_translation(Vec3::new(0.0, -size, 0.0));
        let [low, high] = touched(map, Vec3::new(10.0, size - 20.0, 0.0), KART_REACH + MARGIN);
        assert_eq!(
            (low, high),
            (USizeVec2::new(15, 35), USizeVec2::new(24, 44))
        );

        let last = USizeVec2::splat(CELLS - 1);
        let far = touched(map, Vec3::new(1000.0, -1000.0, 0.0), 1.0);
        assert_eq!(far, [last, last]);
    }

    #[test]
    fn the_headlights_reach_only_marked_cells() {
        // Half a metre for each cell, seen from a low sun.
        let size = CELLS as f32 / 2.0;
        let sun = Transform::default().looking_to(Vec3::new(-1.0, -0.8, 0.4), Vec3::Y);
        let map = Mat4::from_translation(Vec3::new(0.5, 0.5, 0.0))
            * Mat4::from_scale(Vec3::new(1.0, -1.0, -1.0) / size)
            * Mat4::from_quat(sun.rotation.inverse());
        // The last places are at the edges of the map, with a part of the beam outside.
        let places = [
            (3.0, -2.0),
            (20.0, 20.0),
            (-20.0, -20.0),
            (20.0, -20.0),
            (-20.0, 20.0),
        ];
        for (turn, (x, z)) in (0..12).flat_map(|turn| places.map(|place| (turn, place))) {
            let kart = Transform::from_xyz(x, 0.5, z).with_rotation(Quat::from_euler(
                EulerRot::YXZ,
                turn as f32 * 0.55,
                0.2,
                0.1,
            ));
            let map_from_kart = map * kart.to_matrix();
            let mut cells = [[false; CELLS]; CELLS];
            for (row, columns) in lit_rows(map_from_kart) {
                cells[row][columns].fill(true);
            }
            let beam = beam_from_world(&kart);
            let lamps = kart
                .to_matrix()
                .inverse()
                .transform_point3(beam.w_axis.truncate());
            assert!(
                lamps.z < -1.0,
                "the headlights are at the front, not at {lamps}"
            );
            for step in 0..5_000 {
                let part = |k: f32| (step as f32 * k).fract();
                let along = part(0.618_034) * BEAM_REACH;
                let (y, x) = (part(0.754_877_7) * TAU).sin_cos();
                let aside = Vec2::new(x, y) * part(0.569_84).sqrt() * 0.999;
                let aside = aside * (BEAM_START + BEAM_SPREAD * along);
                let at = BEAM_FROM + Vec3::new(aside.x, aside.y - BEAM_DROP * along, -along);

                let seen = beam.transpose() * kart.transform_point(at).extend(1.0);
                assert!(
                    (seen.truncate() - aside.extend(along)).length() < 1e-3,
                    "{seen}"
                );
                let cell = map_from_kart.transform_point3(at).truncate() * CELLS as f32;
                let cell = cell
                    .clamp(Vec2::ZERO, Vec2::splat(CELLS as f32 - 1.0))
                    .as_usizevec2();
                assert!(cells[cell.y][cell.x], "{at} in {cell}, turn {turn}");
            }
            let marked = cells
                .as_flattened()
                .iter()
                .filter(|is_marked| **is_marked)
                .count();
            assert!(marked < CELLS * CELLS / 2, "{marked}");
        }
    }

    #[test]
    fn the_depth_of_the_scenery_is_drawn_first() {
        let mut world = World::new();
        world.init_resource::<Assets<Toy>>();
        let shadows = Shadows::new(
            Casts::new(
                Look::Flat,
                LIGHT,
                Cuboid::from_length(1.0).into(),
                Vec::new(),
            ),
            Handle::default(),
            |_| Handle::default(),
            &mut Assets::default(),
            &mut Assets::default(),
        );
        let scenery = {
            let mut toys = world.resource_mut::<Assets<Toy>>();
            shadows.scenery(&mut toys).next().unwrap()
        };
        let scenery = world.spawn(scenery).id();
        let depth = world.get::<Children>(scenery).unwrap()[0];
        let way = |entity| {
            let toy = world.get::<MeshMaterial3d<Toy>>(entity).unwrap();
            let toy = world.resource::<Assets<Toy>>().get(toy).unwrap();
            (toy.writes, toy.alpha_mode())
        };
        assert_eq!(
            way(scenery),
            (Writes::Colors(Look::Flat), AlphaMode::Opaque)
        );
        assert_eq!(way(depth), (Writes::Depth, AlphaMode::Mask(0.5)));
    }

    #[test]
    fn the_map_leaves_a_metre_around_the_scenery() {
        let mesh = Mesh::from(Cuboid::from_length(1.0));
        let (low, high) = bounds(&mesh, Mat4::from_translation(Vec3::X));
        assert_eq!(low, Vec3::new(-0.5, -1.5, -1.5));
        assert_eq!(high, Vec3::new(2.5, 1.5, 1.5));
    }

    #[test]
    fn the_edges_of_the_shadows_are_smooth() {
        let ImageSampler::Descriptor(sampler) = map(UVec2::ONE).sampler else {
            panic!("a map has its own sampler");
        };
        assert_eq!(sampler.mag_filter, ImageFilterMode::Linear);
        assert_eq!(sampler.min_filter, ImageFilterMode::Linear);
    }

    #[test]
    fn the_relief_keeps_the_shape_with_each_place_once() {
        let mesh = Mesh::from(Cuboid::from_length(1.0));
        let relief = relief(&mesh);
        assert_eq!((mesh.count_vertices(), relief.count_vertices()), (24, 8));
        let corners = |mesh: &Mesh| {
            let places = positions(mesh);
            let indices = mesh.indices().unwrap().iter();
            indices.map(|index| places[index]).collect::<Vec<_>>()
        };
        assert_eq!(corners(&mesh), corners(&relief));
        assert_eq!(relief.attributes().count(), 1);
    }
}
