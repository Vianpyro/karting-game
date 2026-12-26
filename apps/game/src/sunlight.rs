//! What everything lit by the sun is made of, and the shadows, drawn once for all the views.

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
    sampler, texture_depth_2d, uniform_buffer_sized,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderGraphSystems};
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::texture::GpuImage;
use bevy::render::{Extract, ExtractSchedule, GpuResourceAppExt, RenderApp, RenderStartup};
use bevy::shader::{ShaderRef, load_shader_library};

use track::GRID_PLACES;

use crate::Screen;

const MAP: TextureFormat = TextureFormat::Depth16Unorm;
/// Every graphics card can do this much.
const LARGEST: f32 = 8192.0;
/// In pixels for each metre.
const FINEST: f32 = 80.0;
/// Half the side of the box around a kart, from its origin.
pub(crate) const KART_REACH: f32 = 1.85;
const KART_PIXELS: u32 = 288;
/// In pixels of the map, as Bevy does.
const NORMAL_OFFSET: f32 = 1.8;
/// Further from the box of a kart than any lookup.
const MARGIN: f32 = 0.2;
/// As in sun.wesl.
const CELLS: usize = 64;
const MATRIX: usize = 16;
/// Words before the karts in the `Sun` of sun.wesl.
const HEAD: usize = 2 * MATRIX + 4;

pub(crate) fn plugin(app: &mut App) {
    load_shader_library!(app, "sun.wesl");
    embedded_asset!(app, "casters.wesl");
    embedded_asset!(app, "toy.wesl");
    app.add_plugins(MaterialPlugin::<Toy>::default())
        .add_systems(OnExit(Screen::Race), |mut commands: Commands| {
            commands.remove_resource::<Shadows>();
        });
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

/// Lit by the sun. The colour of a vertex holds the roughness in place of the opacity.
#[derive(Asset, Clone, TypePath)]
pub(crate) struct Toy {
    sun: Handle<ShaderBuffer>,
    scenery_map: Handle<Image>,
    kart_map: Handle<Image>,
}

/// Written by hand because the derive only knows a [`ShaderBuffer`] as storage, much slower to read
/// for each pixel than a uniform on NVIDIA cards.
impl AsBindGroup for Toy {
    type Data = ();
    type Param = (
        SRes<RenderAssets<GpuShaderBuffer>>,
        SRes<RenderAssets<GpuImage>>,
    );

    fn label() -> &'static str {
        "toy"
    }

    fn bind_group_data(&self) {}

    fn build_bind_group(
        &self,
        _: &BindGroupLayout,
        _: &RenderDevice,
        (buffers, images): &mut SystemParamItem<'_, '_, Self::Param>,
        _: bool,
        output: &mut BindGroupBuilder,
    ) -> Result<(), AsBindGroupError> {
        let (Some(_), Some(scenery), Some(kart)) = (
            buffers.get(&self.sun),
            images.get(&self.scenery_map),
            images.get(&self.kart_map),
        ) else {
            return Err(AsBindGroupError::RetryNextUpdate);
        };
        let map = |image: &GpuImage| {
            UnpreparedBindingResource::TextureView(
                TextureViewDimension::D2,
                image.texture_view.clone(),
            )
        };
        output.extend([
            (0, UnpreparedBindingResource::ShaderBuffer(self.sun.clone())),
            (1, map(scenery)),
            (2, map(kart)),
            (
                3,
                UnpreparedBindingResource::Sampler(
                    SamplerBindingType::Comparison,
                    kart.sampler.clone(),
                ),
            ),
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
            ),
        )
        .to_vec()
    }
}

impl Material for Toy {
    fn fragment_shader() -> ShaderRef {
        "embedded://game/toy.wesl".into()
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The road is seen from below too.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// What casts the shadows of the race on screen.
#[derive(Clone, Resource)]
pub(crate) struct Shadows {
    toy: Toy,
    sun_from_world: Mat4,
    map_from_sun: Mat4,
    scenery: Handle<Mesh>,
    kart: Handle<Mesh>,
    karts: u32,
}

impl Shadows {
    /// `scenery` is placed in the world, and every kart has the shape of `kart`.
    pub(crate) fn new(
        sun: &Transform,
        [scenery, kart]: [Mesh; 2],
        karts: usize,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> Self {
        let sun_from_world = Mat4::from_quat(sun.rotation.inverse());
        let (low, high) = bounds(&scenery, sun_from_world);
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
            karts as f32,
        ];
        let mut data = Vec::with_capacity(HEAD + MATRIX * GRID_PLACES + CELLS * CELLS);
        data.extend(words(sun_from_world));
        data.extend(words(map_from_sun * sun_from_world));
        data.extend(offsets.map(f32::to_bits));
        data.resize(data.capacity(), 0);
        let mut sun = ShaderBuffer::from(data);
        sun.buffer_usage = BufferUsages::UNIFORM | BufferUsages::COPY_DST;

        let karts = karts as u32;
        Self {
            toy: Toy {
                sun: buffers.add(sun),
                scenery_map: images.add(map(pixels)),
                kart_map: images.add(map(UVec2::new(KART_PIXELS * karts, KART_PIXELS))),
            },
            sun_from_world,
            map_from_sun,
            scenery: meshes.add(scenery),
            kart: meshes.add(kart),
            karts,
        }
    }

    pub(crate) fn toy(&self) -> Toy {
        self.toy.clone()
    }

    pub(crate) fn scenery(&self) -> Handle<Mesh> {
        self.scenery.clone()
    }

    /// Tells where the karts are in this frame.
    pub(crate) fn place<'a>(
        &self,
        karts: impl Iterator<Item = &'a Transform>,
        buffers: &mut Assets<ShaderBuffer>,
    ) {
        let Some(mut buffer) = buffers.get_mut(&self.toy.sun) else {
            return;
        };
        let Some(data) = buffer.cast_slice_mut::<u32>() else {
            return;
        };
        let (places, cells) = data[HEAD..].split_at_mut(MATRIX * GRID_PLACES);
        cells.fill(0);
        let places = places.as_chunks_mut::<MATRIX>().0.iter_mut();
        for (index, (place, kart)) in places.zip(karts).enumerate() {
            let sun_from_kart = self.sun_from_world * kart.to_matrix();
            *place = words(sun_from_kart);
            let [low, high] = touched(self.map_from_sun, sun_from_kart.w_axis.truncate());
            for y in low.y..=high.y {
                for x in low.x..=high.x {
                    cells[y * CELLS + x] |= 1 << index;
                }
            }
        }
    }
}

/// The first and the last cell that the box of a kart touches. What is off the map counts in the
/// cells at its edge.
fn touched(map_from_sun: Mat4, kart: Vec3) -> [USizeVec2; 2] {
    [-1.0, 1.0].map(|side| {
        // The rows of the map go down.
        let corner = kart + Vec3::new(side, -side, 0.0) * (KART_REACH + MARGIN);
        let at = map_from_sun.transform_point3(corner).truncate();
        (at * CELLS as f32)
            .clamp(Vec2::ZERO, Vec2::splat(CELLS as f32 - 1.0))
            .as_usizevec2()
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
        Some(shadows) if shadows.is_changed() => commands.insert_resource(Shadows::clone(shadows)),
        Some(_) => {}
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
            vertex: VertexState {
                shader: self.shader.clone(),
                entry_point: Some(entry.into()),
                buffers: vec![layout.0.get_layout(&[position])?],
                ..default()
            },
            depth_stencil: Some(DepthStencilState {
                format: MAP,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: default(),
                bias: default(),
            }),
            ..default()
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
    for (caster, mesh, map, count) in [
        (Caster::Scenery, &shadows.scenery, &toy.scenery_map, 1),
        (Caster::Kart, &shadows.kart, &toy.kart_map, shadows.karts),
    ] {
        if caster == Caster::Scenery && *done == Some(map.id()) {
            continue;
        }
        let Some(view) = loaded.maps.get(map).map(|map| &map.texture_view) else {
            continue;
        };
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("shadows"),
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(1.0),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..default()
        });
        let span = recorder
            .as_deref()
            .map(|recorder| recorder.pass_span(&mut pass, "shadows"));
        let drawn = (|| {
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
            pass.draw_indexed(first..first + indices, vertex.range.start as i32, 0..count);
            Some(())
        })();
        if let Some(span) = span {
            span.end(&mut pass);
        }
        if caster == Caster::Scenery && drawn.is_some() {
            *done = Some(map.id());
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::direct::Direct;
    use crate::direct::tests::{SIDE, Way, shoot};
    use crate::views::lens;

    /// Seen from above, with only the shadows of the karts.
    fn ground_under_two_karts(world: &mut World) {
        let build = |mut commands: Commands,
                     mut meshes: ResMut<Assets<Mesh>>,
                     mut toys: ResMut<Assets<Toy>>,
                     mut images: ResMut<Assets<Image>>,
                     mut buffers: ResMut<Assets<ShaderBuffer>>| {
            let sun = Transform::from_xyz(0.0, 10.0, 0.0).looking_at(Vec3::ZERO, Vec3::X);
            let mut ground = Mesh::from(Plane3d::default().mesh().size(20.0, 20.0));
            let white = vec![[0.8, 0.8, 0.8, 0.5]; ground.count_vertices()];
            ground.insert_attribute(Mesh::ATTRIBUTE_COLOR, white);
            let kart = Cuboid::from_length(1.0).into();
            let shadows = Shadows::new(
                &sun,
                [ground, kart],
                2,
                &mut meshes,
                &mut images,
                &mut buffers,
            );
            let karts = [(2.0, 1.0), (-2.0, -2.0)].map(|(x, z)| Transform::from_xyz(x, 0.5, z));
            shadows.place(karts.iter(), &mut buffers);
            commands.spawn((DirectionalLight::default(), sun));
            commands.spawn((
                Mesh3d(shadows.scenery()),
                MeshMaterial3d(toys.add(shadows.toy())),
            ));
            commands.spawn((
                lens(),
                Direct,
                Transform::from_xyz(0.0, 8.0, 0.0).looking_at(Vec3::ZERO, Vec3::NEG_Z),
            ));
            commands.insert_resource(shadows);
        };
        world.run_system_once(build).unwrap();
    }

    #[test]
    fn each_kart_darkens_the_ground_below_it() {
        let shot = shoot(Way::Direct, ground_under_two_karts);
        let green = |x: f32, z: f32| {
            let metres = 8.0 * (1.05_f32 / 2.0).tan();
            let pixel = |at: f32| ((at / metres + 1.0) * SIDE as f32 / 2.0) as usize;
            shot.pixels[(pixel(z) * SIDE as usize + pixel(x)) * 4 + 1]
        };
        let lit = green(2.0, -2.0);
        assert!(lit > 100, "{lit}");
        assert_eq!(green(-2.0, 1.0), lit);
        for shadow in [green(2.0, 1.0), green(-2.0, -2.0)] {
            assert!(shadow < lit / 2, "{shadow} beside {lit}");
        }
    }

    #[test]
    fn a_kart_touches_the_cells_around_it() {
        // Half a metre for each cell.
        let size = CELLS as f32 / 2.0;
        let map = Mat4::from_scale(Vec3::new(1.0, -1.0, -1.0) / size)
            * Mat4::from_translation(Vec3::new(0.0, -size, 0.0));
        let [low, high] = touched(map, Vec3::new(10.0, size - 20.0, 0.0));
        assert_eq!(
            (low, high),
            (USizeVec2::new(15, 35), USizeVec2::new(24, 44))
        );

        let last = USizeVec2::splat(CELLS - 1);
        let far = touched(map, Vec3::new(1000.0, -1000.0, 0.0));
        assert_eq!(far, [last, last]);
    }
}
