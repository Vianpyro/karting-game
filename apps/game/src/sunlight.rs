//! What everything lit by the sun is made of, and the shadows, drawn once for all the views.

use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::core_pipeline::schedule::camera_driver;
use bevy::ecs::system::SystemParam;
use bevy::image::{ImageCompareFunction, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{MeshVertexBufferLayoutRef, VertexAttributeValues};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::mesh::{RenderMesh, RenderMeshBufferInfo};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::storage_buffer_read_only_sized;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderGraph, RenderGraphSystems};
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::texture::GpuImage;
use bevy::render::{Extract, ExtractSchedule, GpuResourceAppExt, RenderApp, RenderStartup};
use bevy::shader::{ShaderRef, load_shader_library};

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
/// Vectors before the karts in the `Sun` of sun.wesl.
const HEAD: usize = 9;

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
#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub(crate) struct Toy {
    #[storage(0, read_only)]
    sun: Handle<ShaderBuffer>,
    #[texture(1, sample_type = "depth")]
    scenery_map: Handle<Image>,
    #[texture(2, sample_type = "depth")]
    #[sampler(3, sampler_type = "comparison")]
    kart_map: Handle<Image>,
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
        let offsets = Vec4::new(
            NORMAL_OFFSET / fineness,
            NORMAL_OFFSET * 2.0 * KART_REACH / KART_PIXELS as f32,
            KART_REACH,
            0.0,
        );
        let mut data = Vec::with_capacity(HEAD + 4 * karts);
        data.extend(columns(sun_from_world));
        data.extend(columns(map_from_sun * sun_from_world));
        data.push(offsets);
        data.resize(HEAD + 4 * karts, Vec4::ZERO);

        let karts = karts as u32;
        Self {
            toy: Toy {
                sun: buffers.add(ShaderBuffer::from(data)),
                scenery_map: images.add(map(pixels)),
                kart_map: images.add(map(UVec2::new(KART_PIXELS * karts, KART_PIXELS))),
            },
            sun_from_world,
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
        let Some(data) = buffer.cast_slice_mut::<Vec4>() else {
            return;
        };
        for (place, kart) in data[HEAD..].as_chunks_mut::<4>().0.iter_mut().zip(karts) {
            *place = columns(self.sun_from_world * kart.to_matrix());
        }
    }
}

fn columns(matrix: Mat4) -> [Vec4; 4] {
    [matrix.x_axis, matrix.y_axis, matrix.z_axis, matrix.w_axis]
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
                storage_buffer_read_only_sized(false, None),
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
