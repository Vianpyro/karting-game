//! Takes the grain out of a picture lit by rays, then gives it the colours of the game.

use bevy::asset::{AssetServer, embedded_asset, load_embedded_asset};
use bevy::core_pipeline::core_3d::{main_opaque_pass_3d, main_transparent_pass_3d};
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::diagnostic::FrameCount;
use bevy::image::ToExtents;
use bevy::prelude::*;
use bevy::render::camera::{ExtractedCamera, TemporalJitter};
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::render_resource::binding_types::{
    sampler, texture_2d, texture_depth_2d, texture_storage_2d, uniform_buffer,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::{CachedTexture, TextureCache};
use bevy::render::view::{ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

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

pub(super) fn plugin(app: &mut App) {
    embedded_asset!(app, "develop.wesl");
    app.add_plugins(ExtractComponentPlugin::<Developed>::default());
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render
        .add_systems(RenderStartup, prepare)
        .add_systems(
            Render,
            (
                shift.in_set(RenderSystems::PrepareViews),
                keep.in_set(RenderSystems::PrepareResources),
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
}

fn prepare(
    mut commands: Commands,
    device: Res<RenderDevice>,
    assets: Res<AssetServer>,
    pipelines: Res<PipelineCache>,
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
    commands.insert_resource(Darkroom {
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

fn develop(
    view: ViewQuery<(
        &ViewTarget,
        &ViewPrepassTextures,
        &ViewUniformOffset,
        &Memory,
    )>,
    darkroom: Option<Res<Darkroom>>,
    pipelines: Res<PipelineCache>,
    uniforms: Res<ViewUniforms>,
    device: Res<RenderDevice>,
    mut context: RenderContext,
) {
    let (target, drawn, offset, memory) = view.into_inner();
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
        Some(surfaces),
        Some(depths),
        Some(motions),
    ) = (
        passes,
        uniforms.uniforms.binding(),
        drawn.deferred_view(),
        drawn.depth_only_view(),
        drawn.motion_vectors_view(),
    )
    else {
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
    // Writing to `spare` changes nothing that is read later.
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
            turn(old_light, old_places, old_picture, new_light, new_places),
        ),
        (
            "smooth 1",
            first,
            turn(new_light, new_places, old_picture, work, new_picture),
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
                work,
                new_places,
                old_picture,
                shown.destination,
                new_picture,
            ),
        ),
    ];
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
        let span = recorder.time_span(&mut pass, *name);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[offset.offset]);
        pass.dispatch_workgroups(size.width.div_ceil(8), size.height.div_ceil(8), 1);
        span.end(&mut pass);
    }
}
