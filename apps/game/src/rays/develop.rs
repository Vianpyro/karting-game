//! Takes the grain out of a picture lit by rays, then gives it the colours of the game.

use bevy::asset::{AssetServer, embedded_asset, load_embedded_asset};
use bevy::core_pipeline::core_3d::{main_opaque_pass_3d, main_transparent_pass_3d};
use bevy::core_pipeline::prepass::{
    PreviousViewData, PreviousViewUniformOffset, PreviousViewUniforms, ViewPrepassTextures,
};
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::diagnostic::FrameCount;
use bevy::ecs::system::SystemParam;
use bevy::image::ToExtents;
use bevy::prelude::*;
use bevy::render::camera::{ExtractedCamera, TemporalJitter};
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{
    sampler, texture_2d, texture_depth_2d, texture_storage_2d, uniform_buffer, uniform_buffer_sized,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::storage::GpuShaderBuffer;
use bevy::render::texture::{CachedTexture, TextureCache};
use bevy::render::view::{ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems, init_gpu_resource};
use bevy::solari::scene::RaytracingSceneBindings;

use crate::sunlight::Shadows;

const FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const PASSES: [&str; 7] = [
    "remember",
    "smooth_1",
    "smooth_2",
    "smooth_4",
    "smooth_8",
    "smooth_16",
    "compose",
];

/// On a camera whose light comes from rays.
#[derive(Clone, Component, Copy, Default, ExtractComponent)]
#[extract_app(RenderApp)]
#[require(TemporalJitter)]
pub(super) struct Developed;

/// As in beams.wesl.
const GLOWS: usize = 64;

/// A small ball of light that moves.
#[derive(Clone, Copy, Default, ShaderType)]
pub(super) struct Glow {
    pub(super) position: Vec3,
    pub(super) radius: f32,
    pub(super) color: Vec3,
}

/// Those that light the picture. The first one without a radius ends them.
#[derive(Clone, ExtractResource, Resource, ShaderType)]
#[extract_app(RenderApp)]
pub(super) struct Glows {
    all: [Glow; GLOWS],
}

impl Default for Glows {
    fn default() -> Self {
        Self::nearest([])
    }
}

impl Glows {
    /// What comes after the last place is left out.
    pub(super) fn nearest(glows: impl IntoIterator<Item = Glow>) -> Self {
        let mut all = [Glow::default(); GLOWS];
        for (place, glow) in all.iter_mut().zip(glows) {
            *place = glow;
        }
        Self { all }
    }
}

#[derive(Default, Resource)]
struct Lit(UniformBuffer<Glows>);

fn send(
    glows: Res<Glows>,
    mut lit: ResMut<Lit>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    lit.0.set(glows.clone());
    lit.0.write_buffer(&device, &queue);
}

pub(super) fn plugin(app: &mut App) {
    embedded_asset!(app, "develop.wesl");
    embedded_asset!(app, "beams.wesl");
    app.init_resource::<Glows>().add_plugins((
        ExtractComponentPlugin::<Developed>::default(),
        ExtractResourcePlugin::<Glows>::default(),
    ));
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render
        .init_resource::<Lit>()
        .add_systems(
            RenderStartup,
            prepare
                .after(init_gpu_resource::<RaytracingSceneBindings>)
                .run_if(resource_exists::<RaytracingSceneBindings>),
        )
        .add_systems(
            Render,
            (
                shift.in_set(RenderSystems::PrepareViews),
                (keep, send).in_set(RenderSystems::PrepareResources),
            ),
        )
        .add_systems(
            Core3d,
            // What is seen through comes after, as it has no surface that the filter knows.
            develop
                .after(main_opaque_pass_3d)
                .before(main_transparent_pass_3d)
                .in_set(Core3dSystems::MainPass),
        );
}

#[derive(Resource)]
struct Darkroom {
    layout: BindGroupLayoutDescriptor,
    smoothly: Sampler,
    passes: [CachedComputePipelineId; PASSES.len()],
    beams: CachedComputePipelineId,
    beams_layout: BindGroupLayoutDescriptor,
}

fn prepare(
    mut commands: Commands,
    device: Res<RenderDevice>,
    assets: Res<AssetServer>,
    pipelines: Res<PipelineCache>,
    scene: Res<RaytracingSceneBindings>,
) {
    let picture = || texture_2d(TextureSampleType::Float { filterable: true });
    let written = || texture_storage_2d(FORMAT, StorageTextureAccess::WriteOnly);
    let layout = BindGroupLayoutDescriptor::new(
        "develop",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<ViewUniform>(true),
                texture_2d(TextureSampleType::Uint),
                texture_depth_2d(),
                picture(),
                picture(),
                picture(),
                picture(),
                picture(),
                sampler(SamplerBindingType::Filtering),
                written(),
                written(),
                uniform_buffer::<PreviousViewData>(true),
            ),
        ),
    );
    let shader: Handle<Shader> = load_embedded_asset!(assets.as_ref(), "develop.wesl");
    let passes = PASSES.map(|name| {
        pipelines.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(name.into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some(name.into()),
            ..default()
        })
    });
    let beams_layout = BindGroupLayoutDescriptor::new(
        "beams",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<ViewUniform>(true),
                uniform_buffer_sized(false, None),
                texture_2d(TextureSampleType::Uint),
                texture_depth_2d(),
                picture(),
                written(),
                uniform_buffer::<Glows>(false),
            ),
        ),
    );
    let beams = pipelines.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("beams".into()),
        layout: vec![scene.bind_group_layout.clone(), beams_layout.clone()],
        shader: load_embedded_asset!(assets.as_ref(), "beams.wesl"),
        entry_point: Some("beams".into()),
        ..default()
    });
    commands.insert_resource(Darkroom {
        beams,
        beams_layout,
        layout,
        smoothly: device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        }),
        passes,
    });
}

/// Each picture is drawn from a place a fraction of a pixel away, so that their mean has smooth edges.
fn shift(frame: Res<FrameCount>, mut cameras: Query<&mut TemporalJitter, With<Developed>>) {
    let part = |base: u32| {
        let (mut left, mut share, mut sum) = (frame.0 % 16 + 1, 1.0, 0.0);
        while left > 0 {
            share /= base as f32;
            sum += share * (left % base) as f32;
            left /= base;
        }
        sum - 0.5
    };
    for mut jitter in &mut cameras {
        jitter.offset = Vec2::new(part(2), part(3));
    }
}

/// What a camera remembers from one picture to the next, and what it works on.
#[derive(Component)]
struct Memory {
    light: [CachedTexture; 2],
    places: [CachedTexture; 2],
    pictures: [CachedTexture; 2],
    work: [CachedTexture; 2],
}

fn keep(
    mut commands: Commands,
    mut cache: ResMut<TextureCache>,
    device: Res<RenderDevice>,
    frame: Res<FrameCount>,
    cameras: Query<(Entity, &ExtractedCamera), With<Developed>>,
) {
    for (entity, camera) in &cameras {
        let Some(size) = camera.physical_target_size else {
            continue;
        };
        let mut pair = |labels: [&'static str; 2]| {
            let mut both = labels.map(|label| {
                cache.get(
                    &device,
                    TextureDescriptor {
                        label: Some(label),
                        size: size.to_extents(),
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: TextureDimension::D2,
                        format: FORMAT,
                        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING,
                        view_formats: &[],
                    },
                )
            });
            if !frame.0.is_multiple_of(2) {
                both.swap(0, 1);
            }
            both
        };
        commands.entity(entity).insert(Memory {
            light: pair(["light a", "light b"]),
            places: pair(["places a", "places b"]),
            pictures: pair(["pictures a", "pictures b"]),
            work: pair(["work a", "work b"]),
        });
    }
}

/// What the passes read beside the pictures.
#[derive(SystemParam)]
struct Loaded<'w> {
    pipelines: Res<'w, PipelineCache>,
    uniforms: Res<'w, ViewUniforms>,
    past: Res<'w, PreviousViewUniforms>,
    scene: Option<Res<'w, RaytracingSceneBindings>>,
    shadows: Option<Res<'w, Shadows>>,
    buffers: Res<'w, RenderAssets<GpuShaderBuffer>>,
    lit: Res<'w, Lit>,
}

fn develop(
    view: ViewQuery<(
        &ViewTarget,
        &ViewPrepassTextures,
        &ViewUniformOffset,
        &PreviousViewUniformOffset,
        &Memory,
    )>,
    darkroom: Option<Res<Darkroom>>,
    loaded: Loaded,
    device: Res<RenderDevice>,
    mut context: RenderContext,
) {
    let (target, drawn, offset, offset_before, memory) = view.into_inner();
    let Loaded {
        pipelines,
        uniforms,
        past,
        scene,
        shadows,
        buffers,
        lit,
    } = loaded;
    let Some(darkroom) = darkroom else { return };
    let passes = darkroom
        .passes
        .map(|pass| pipelines.get_compute_pipeline(pass));
    let (
        [
            Some(remember),
            Some(first),
            Some(second),
            Some(third),
            Some(fourth),
            Some(fifth),
            Some(compose),
        ],
        Some(uniform),
        Some(before),
        Some(surfaces),
        Some(depths),
        Some(motions),
    ) = (
        passes,
        uniforms.uniforms.binding(),
        past.uniforms.binding(),
        drawn.deferred_view(),
        drawn.depth_only_view(),
        drawn.motion_vectors_view(),
    )
    else {
        return;
    };
    let (Some(beams), Some(scene), Some(sun), Some(glows)) = (
        pipelines.get_compute_pipeline(darkroom.beams),
        scene.as_ref().and_then(|it| it.bind_group.as_ref()),
        shadows.and_then(|it| buffers.get(it.sun())),
        lit.0.binding(),
    ) else {
        return;
    };
    let shown = target.post_process_write();
    let layout = pipelines.get_bind_group_layout(&darkroom.layout);
    let Memory {
        light,
        places,
        pictures,
        work,
    } = memory;
    // Only some passes write to `spare`.
    let turn = |light: &TextureView,
                places: &TextureView,
                last: &TextureView,
                out: &TextureView,
                spare: &TextureView| {
        device.create_bind_group(
            "develop",
            &layout,
            &BindGroupEntries::sequential((
                uniform.clone(),
                surfaces,
                depths,
                motions,
                shown.source,
                light,
                places,
                last,
                &darkroom.smoothly,
                out,
                spare,
                before.clone(),
            )),
        )
    };
    let [old_light, new_light] = light.each_ref().map(|one| &one.default_view);
    let [old_places, new_places] = places.each_ref().map(|one| &one.default_view);
    let [old_picture, new_picture] = pictures.each_ref().map(|one| &one.default_view);
    let [work, other] = work.each_ref().map(|one| &one.default_view);
    let turns = [
        (
            "remember",
            remember,
            turn(old_light, old_places, old_picture, other, new_places),
        ),
        (
            "smooth 1",
            first,
            turn(other, new_places, old_picture, work, new_light),
        ),
        (
            "smooth 2",
            second,
            turn(work, new_places, old_picture, other, new_picture),
        ),
        (
            "smooth 4",
            third,
            turn(other, new_places, old_picture, work, new_picture),
        ),
        (
            "smooth 8",
            fourth,
            turn(work, new_places, old_picture, other, new_picture),
        ),
        (
            "smooth 16",
            fifth,
            turn(other, new_places, old_picture, work, new_picture),
        ),
        (
            "compose",
            compose,
            turn(
                other,
                new_light,
                old_picture,
                shown.destination,
                new_picture,
            ),
        ),
    ];
    let beams_group = device.create_bind_group(
        "beams",
        &pipelines.get_bind_group_layout(&darkroom.beams_layout),
        &BindGroupEntries::sequential((
            uniform.clone(),
            sun.buffer.as_entire_binding(),
            surfaces,
            depths,
            work,
            other,
            glows,
        )),
    );
    let size = target.main_texture().size();
    let recorder = context.diagnostic_recorder();
    let recorder = recorder.as_deref();
    let mut pass = context
        .command_encoder()
        .begin_compute_pass(&ComputePassDescriptor {
            label: Some("develop"),
            timestamp_writes: None,
        });
    for (name, pipeline, group) in &turns {
        if *name == "compose" {
            let span = recorder.time_span(&mut pass, "beams");
            pass.set_pipeline(beams);
            pass.set_bind_group(0, scene, &[]);
            pass.set_bind_group(1, &beams_group, &[offset.offset]);
            pass.dispatch_workgroups(size.width.div_ceil(8), size.height.div_ceil(8), 1);
            span.end(&mut pass);
        }
        let span = recorder.time_span(&mut pass, *name);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[offset.offset, offset_before.offset]);
        pass.dispatch_workgroups(size.width.div_ceil(8), size.height.div_ceil(8), 1);
        span.end(&mut pass);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glow_without_a_radius_ends_the_others() {
        let glow = |radius| Glow {
            radius,
            ..default()
        };
        let some = Glows::nearest([glow(1.0), glow(2.0)]);
        assert_eq!([0, 1, 2].map(|n| some.all[n].radius), [1.0, 2.0, 0.0]);
        let many = Glows::nearest((1..=GLOWS + 6).map(|n| glow(n as f32)));
        assert_eq!(many.all[GLOWS - 1].radius, GLOWS as f32);
    }
}
