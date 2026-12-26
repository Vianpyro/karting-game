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
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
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
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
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

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeSet;

    use bevy::camera::RenderTarget;
    use bevy::diagnostic::DiagnosticsStore;
    use bevy::gilrs::GilrsPlugin;
    use bevy::log::LogPlugin;
    use bevy::render::camera::extract_cameras;
    use bevy::render::diagnostic::RenderDiagnosticsPlugin;
    use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
    use bevy::render::gpu_readback::{Readback, ReadbackComplete};
    use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
    use bevy::render::render_resource::{PollType, TextureFormat, TextureUsages};
    use bevy::render::renderer::RenderDevice;
    use bevy::render::sync_world::RenderEntity;
    use bevy::render::view::prepare_windows;
    use bevy::render::{Extract, ExtractSchedule, RenderPlugin};
    use bevy::window::ExitCondition;
    use bevy::winit::WinitPlugin;

    use super::*;
    use crate::sunlight;
    use crate::views::lens;

    /// Rows of this many pixels are read back without padding.
    pub(crate) const SIDE: u32 = 64;
    const CLEAR: Color = Color::srgb(0.2, 0.4, 0.7);
    /// Enough to draw everything, then to read it back.
    const FRAMES: usize = 6;
    /// Copying a picture can round a channel.
    const ROUNDING: u8 = 1;

    #[derive(Clone, Copy, Debug)]
    pub(crate) enum Way {
        Bevy,
        /// With the plugin, on cameras that do not ask for it.
        Unmarked,
        Direct,
    }

    /// What the window shows, since a test has none on a screen.
    #[derive(Clone, ExtractResource, Resource)]
    #[extract_app(RenderApp)]
    struct Shown(Handle<Image>);

    #[derive(Default, Resource)]
    struct Read(Vec<u8>);

    pub(crate) struct Shot {
        pub(crate) pixels: Vec<u8>,
        /// Among those that tell who drew.
        passes: Vec<&'static str>,
    }

    fn open_window(
        mut commands: Commands,
        window: Extract<Single<(RenderEntity, &Window)>>,
        opened: Query<(), With<ExtractedWindow>>,
    ) {
        if !opened.is_empty() {
            return;
        }
        let (entity, window) = **window;
        commands.entity(entity).insert(ExtractedWindow {
            physical_width: window.physical_width(),
            physical_height: window.physical_height(),
            present_mode: window.present_mode,
            desired_maximum_frame_latency: None,
            swap_chain_texture_view: None,
            swap_chain_texture: None,
            swap_chain_texture_format: None,
            swap_chain_texture_view_format: None,
            size_changed: false,
            present_mode_changed: false,
            alpha_mode: window.composite_alpha_mode,
            needs_initial_present: false,
        });
    }

    /// As late in the frame as a window gives what to draw on.
    fn fill_window(
        mut window: Single<&mut ExtractedWindow>,
        shown: Res<Shown>,
        images: Res<RenderAssets<GpuImage>>,
    ) {
        if let Some(image) = images.get(&shown.0) {
            window.swap_chain_texture_view = Some(image.texture_view.clone());
            window.swap_chain_texture_view_format = Some(image.view_format());
        }
    }

    pub(crate) fn shoot(way: Way, scene: fn(&mut World)) -> Shot {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        resolution: (SIDE, SIDE).into(),
                        ..default()
                    }),
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .set(RenderPlugin {
                    synchronous_pipeline_compilation: true,
                    ..default()
                })
                .disable::<GilrsPlugin>()
                .disable::<LogPlugin>()
                .disable::<WinitPlugin>()
                .disable::<PipelinedRenderingPlugin>(),
        )
        .add_plugins((
            RenderDiagnosticsPlugin,
            sunlight::plugin,
            ExtractResourcePlugin::<Shown>::default(),
        ))
        .insert_resource(ClearColor(CLEAR))
        .init_resource::<Read>();
        app.sub_app_mut(RenderApp)
            .add_systems(ExtractSchedule, open_window.before(extract_cameras))
            .add_systems(
                Render,
                fill_window
                    .in_set(RenderSystems::PrepareViews)
                    .before(prepare_windows),
            );
        if !matches!(way, Way::Bevy) {
            app.add_plugins(plugin);
        }
        app.finish();
        app.cleanup();

        // The format of most windows, while Bevy draws in another one.
        let mut shown = Image::new_target_texture(SIDE, SIDE, TextureFormat::Bgra8UnormSrgb, None);
        shown.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let world = app.world_mut();
        let shown = world.resource_mut::<Assets<Image>>().add(shown);
        world.insert_resource(Shown(shown.clone()));
        world.spawn(Readback::texture(shown)).observe(
            |read: On<ReadbackComplete>, mut last: ResMut<Read>| last.0.clone_from(&read.data),
        );
        scene(world);
        if matches!(way, Way::Unmarked) {
            let mut marked = world.query_filtered::<Entity, With<Direct>>();
            for camera in marked.iter(world).collect::<Vec<_>>() {
                world.entity_mut(camera).remove::<Direct>();
            }
        }
        for _ in 0..FRAMES {
            app.update();
            // A slow renderer would still be giving back the first frames.
            let device = app.world().resource::<RenderDevice>();
            device
                .poll(PollType::wait_indefinitely())
                .expect("the frame is drawn");
        }
        let times = app.world().resource::<DiagnosticsStore>();
        let is_timed = |pass: &str| {
            let path = format!("render/{pass}/elapsed_cpu");
            times.iter().any(|time| time.path().as_str() == path)
        };
        let mut passes = vec!["main_opaque_pass_3d", "view", "ui", "upscaling"];
        passes.retain(|pass| is_timed(pass));
        Shot {
            pixels: app.world().resource::<Read>().0.clone(),
            passes,
        }
    }

    #[track_caller]
    fn compare(a: &Shot, b: &Shot) {
        assert_eq!(a.pixels.len(), b.pixels.len());
        let away = a.pixels.iter().zip(&b.pixels).map(|(a, b)| a.abs_diff(*b));
        let furthest = away.max();
        assert!(furthest <= Some(ROUNDING), "{furthest:?} away");
    }

    #[track_caller]
    fn check(scene: fn(&mut World), passes: &[&str]) {
        let bevy = shoot(Way::Bevy, scene);
        let colors: BTreeSet<_> = bevy.pixels.chunks(4).collect();
        assert!(colors.len() > 2, "the scene shows nothing: {colors:?}");
        let direct = shoot(Way::Direct, scene);
        assert_eq!(direct.passes, passes);
        compare(&direct, &bevy);
    }

    /// Looks at one object of each kind that a view draws.
    fn view(world: &mut World) -> Entity {
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Cuboid::from_length(1.0));
        for (x, color, alpha_mode) in [
            (-0.7, Color::srgb(0.9, 0.2, 0.1), AlphaMode::Opaque),
            (0.0, Color::srgb(0.1, 0.8, 0.2), AlphaMode::Mask(0.5)),
            (0.7, Color::srgba(0.9, 0.9, 0.1, 0.5), AlphaMode::Blend),
        ] {
            let material = StandardMaterial {
                base_color: color,
                alpha_mode,
                unlit: true,
                ..default()
            };
            let material = world
                .resource_mut::<Assets<StandardMaterial>>()
                .add(material);
            world.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material),
                Transform::from_xyz(x, x * 0.3, x).with_rotation(Quat::from_rotation_y(0.6)),
            ));
        }
        let at = Transform::from_xyz(0.0, 0.8, 3.5).looking_at(Vec3::ZERO, Vec3::Y);
        world.spawn((lens(), Direct, at)).id()
    }

    fn label(world: &mut World, camera: Entity) {
        world.spawn((
            UiTargetCamera(camera),
            BackgroundColor(Color::srgba(0.9, 0.1, 0.9, 0.6)),
            Node {
                width: percent(50),
                height: percent(50),
                ..default()
            },
        ));
    }

    fn labelled_view(world: &mut World) {
        let camera = view(world);
        label(world, camera);
    }

    #[test]
    fn a_view_looks_as_bevy_draws_it() {
        check(|world| _ = view(world), &["view"]);
    }

    #[test]
    fn a_view_without_antialiasing_looks_as_bevy_draws_it() {
        let scene = |world: &mut World| {
            let camera = view(world);
            world.entity_mut(camera).insert(Msaa::Off);
        };
        check(scene, &["view"]);
    }

    #[test]
    fn the_interface_is_drawn_over_a_view() {
        check(labelled_view, &["view", "ui"]);
    }

    #[test]
    fn the_pictures_of_the_views_are_drawn_on_the_screen() {
        let scene = |world: &mut World| {
            let format = TextureFormat::Rgba8UnormSrgb;
            let picture = Image::new_target_texture(SIDE, SIDE, format, None);
            let picture = world.resource_mut::<Assets<Image>>().add(picture);
            let camera = view(world);
            world
                .entity_mut(camera)
                .insert(RenderTarget::Image(picture.clone().into()));
            let order = Camera {
                order: 1,
                ..default()
            };
            let front = world.spawn((Camera2d, Msaa::Off, Direct, order)).id();
            world.spawn((
                UiTargetCamera(front),
                ImageNode::new(picture),
                Node {
                    width: percent(70),
                    height: percent(70),
                    ..default()
                },
            ));
            label(world, front);
        };
        check(scene, &["view", "ui"]);
    }

    #[test]
    fn a_camera_that_does_not_ask_is_left_to_bevy() {
        let unmarked = shoot(Way::Unmarked, labelled_view);
        assert_eq!(unmarked.passes, ["main_opaque_pass_3d", "ui", "upscaling"]);
        compare(&unmarked, &shoot(Way::Bevy, labelled_view));
    }
}
