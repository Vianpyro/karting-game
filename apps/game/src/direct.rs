//! Draws the race straight into what is shown, where Bevy draws beside it and copies.

use bevy::core_pipeline::core_3d::{
    AlphaMask3d, Opaque3d, Transparent3d, main_opaque_pass_3d, main_transparent_pass_3d,
};
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems, Core3d, Core3dSystems};
use bevy::core_pipeline::upscaling::upscaling;
use bevy::ecs::schedule::ScheduleCleanupPolicy::RemoveSystemsOnly;
use bevy::prelude::*;
use bevy::render::camera::{ExtractedCamera, NormalizedRenderTargetExt};
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_phase::{ViewBinnedRenderPhases, ViewSortedRenderPhases};
use bevy::render::render_resource::{
    LoadOp, Operations, RenderPassColorAttachment, RenderPassDescriptor, StoreOp,
};
use bevy::render::renderer::{CurrentView, RenderContext, ViewQuery};
use bevy::render::sync_world::MainEntity;
use bevy::render::texture::{GpuImage, ManualTextureViews};
use bevy::render::view::{ExtractedView, ExtractedWindow, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::ui_render::{TransparentUi, UiCameraView, UiViewTarget, ui_pass};

/// On a camera that is the first to draw on its target, and whose picture nothing else reads or
/// changes: no effect, no prepass overlay, no wireframe.
#[derive(Clone, Component, Copy, Default, ExtractComponent)]
#[extract_app(RenderApp)]
pub(crate) struct Direct;

pub(crate) fn plugin(app: &mut App) {
    app.add_plugins(ExtractComponentPlugin::<Direct>::default());
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render.add_systems(
        Render,
        match_format
            .after(RenderSystems::ExtractCommands)
            .before(RenderSystems::PrepareAssets),
    );
    // Systems get a condition only where they are added.
    let removed = [
        render.remove_systems_in_set(Core3d, main_opaque_pass_3d, RemoveSystemsOnly),
        render.remove_systems_in_set(Core3d, main_transparent_pass_3d, RemoveSystemsOnly),
        render.remove_systems_in_set(Core3d, ui_pass, RemoveSystemsOnly),
        render.remove_systems_in_set(Core3d, upscaling, RemoveSystemsOnly),
        render.remove_systems_in_set(Core2d, ui_pass, RemoveSystemsOnly),
        render.remove_systems_in_set(Core2d, upscaling, RemoveSystemsOnly),
    ];
    assert!(
        removed.iter().all(|count| matches!(count, Ok(1))),
        "Bevy no longer has the passes that this replaces: {removed:?}"
    );
    render
        .add_systems(
            Core3d,
            (
                (
                    (main_opaque_pass_3d, main_transparent_pass_3d)
                        .chain()
                        .distributive_run_if(not(is_direct)),
                    draw_view.run_if(is_direct),
                )
                    .in_set(Core3dSystems::MainPass),
                (
                    (ui_pass, upscaling)
                        .chain()
                        .distributive_run_if(not(is_direct)),
                    draw_ui.run_if(is_direct),
                )
                    .after(Core3dSystems::PostProcess),
            ),
        )
        .add_systems(
            Core2d,
            (
                (ui_pass, upscaling)
                    .chain()
                    .distributive_run_if(not(is_direct)),
                draw_ui.run_if(is_direct),
            )
                .after(Core2dSystems::PostProcess),
        );
}

fn is_direct(view: Option<Res<CurrentView>>, direct: Query<(), With<Direct>>) -> bool {
    view.is_some_and(|view| direct.contains(view.0))
}

/// Bevy draws in the format of a window only through a copy.
fn match_format(
    cameras: Query<(Entity, &ExtractedCamera), With<Direct>>,
    mut views: Query<&mut ExtractedView>,
    interfaces: Query<&UiCameraView>,
    windows: Query<(MainEntity, &ExtractedWindow)>,
    images: Res<RenderAssets<GpuImage>>,
    others: Res<ManualTextureViews>,
) {
    for (entity, camera) in &cameras {
        let shown = camera
            .target
            .as_ref()
            .and_then(|target| target.get_texture_view_format(&windows, &images, &others));
        let Some(format) = shown else { continue };
        let interface = interfaces.get(entity).ok().map(|view| view.0);
        for entity in [Some(entity), interface].into_iter().flatten() {
            if let Ok(mut view) = views.get_mut(entity) {
                view.target_format = format;
            }
        }
    }
}

/// False for the one frame in which a window has just appeared.
fn has_its_format(target: &ViewTarget) -> bool {
    target.out_texture_view_format() == Some(target.main_texture_format())
}

fn draw_view(
    world: &World,
    view: ViewQuery<(
        &ExtractedCamera,
        &ExtractedView,
        &ViewTarget,
        &ViewDepthStencilTexture,
    )>,
    opaque: Res<ViewBinnedRenderPhases<Opaque3d>>,
    masked: Res<ViewBinnedRenderPhases<AlphaMask3d>>,
    transparent: Res<ViewSortedRenderPhases<Transparent3d>>,
    clear: Res<ClearColor>,
    mut context: RenderContext,
) {
    let entity = view.entity();
    let (camera, extracted, target, depth) = view.into_inner();
    let id = &extracted.retained_view_entity;
    let (Some(opaque), Some(masked), Some(transparent)) =
        (opaque.get(id), masked.get(id), transparent.get(id))
    else {
        return;
    };
    if !has_its_format(target) {
        return;
    }
    let Some(shown) = target.out_texture_color_attachment(None) else {
        return;
    };
    let color = match target.sampled_main_texture_view() {
        Some(samples) => RenderPassColorAttachment {
            view: samples,
            depth_slice: None,
            resolve_target: Some(shown.view),
            ops: Operations {
                load: LoadOp::Clear(clear.0.to_linear().into()),
                store: StoreOp::Discard,
            },
        },
        None => RenderPassColorAttachment {
            ops: Operations {
                load: LoadOp::Clear(clear.0.to_linear().into()),
                store: StoreOp::Store,
            },
            ..shown
        },
    };
    let recorder = context.diagnostic_recorder();
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("view"),
        color_attachments: &[Some(color)],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Discard)),
        ..default()
    });
    let span = recorder
        .as_deref()
        .map(|recorder| recorder.pass_span(&mut pass, "view"));
    if let Some(viewport) = &camera.viewport {
        pass.set_camera_viewport(viewport);
    }
    let drawn = opaque
        .render(&mut pass, world, entity)
        .and_then(|()| masked.render(&mut pass, world, entity))
        .and_then(|()| transparent.render(&mut pass, world, entity));
    if let Err(error) = drawn {
        error!("a view was not drawn: {error:?}");
    }
    if let Some(span) = span {
        span.end(&mut pass);
    }
}

fn draw_ui(
    world: &World,
    view: ViewQuery<(&ExtractedCamera, &ViewTarget, &UiCameraView)>,
    interfaces: Query<&ExtractedView, With<UiViewTarget>>,
    phases: Res<ViewSortedRenderPhases<TransparentUi>>,
    clear: Res<ClearColor>,
    mut context: RenderContext,
) {
    let (camera, target, &UiCameraView(entity)) = view.into_inner();
    let phase = interfaces
        .get(entity)
        .ok()
        .and_then(|view| phases.get(&view.retained_view_entity));
    let Some(phase) = phase else { return };
    let is_drawn = target.needs_present();
    if !has_its_format(target) || (is_drawn && phase.items.is_empty()) {
        return;
    }
    let Some(color) = target.out_texture_color_attachment(Some(clear.0.to_linear())) else {
        return;
    };
    let recorder = context.diagnostic_recorder();
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("ui"),
        color_attachments: &[Some(color)],
        ..default()
    });
    let span = recorder
        .as_deref()
        .map(|recorder| recorder.pass_span(&mut pass, "ui"));
    if let Some(viewport) = &camera.viewport {
        pass.set_camera_viewport(viewport);
    }
    if let Err(error) = phase.render(&mut pass, world, entity) {
        error!("the interface was not drawn: {error:?}");
    }
    if let Some(span) = span {
        span.end(&mut pass);
    }
}
