//! Draws the race straight into what is shown, where Bevy draws beside it and copies.

use bevy::camera::NormalizedRenderTarget;
use bevy::core_pipeline::core_3d::{
    AlphaMask3d, Opaque3d, Transparent3d, main_opaque_pass_3d, main_transparent_pass_3d,
};
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems, Core3d, Core3dSystems};
use bevy::core_pipeline::upscaling::upscaling;
use bevy::ecs::schedule::ScheduleCleanupPolicy::RemoveSystemsOnly;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::camera::{ExtractedCamera, NormalizedRenderTargetExt};
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_phase::{
    TrackedRenderPass, ViewBinnedRenderPhases, ViewSortedRenderPhases,
};
use bevy::render::render_resource::{
    LoadOp, Operations, RenderPassColorAttachment, RenderPassDescriptor, StoreOp,
};
use bevy::render::renderer::{CurrentView, RenderContext, ViewQuery};
use bevy::render::sync_world::MainEntity;
use bevy::render::texture::{GpuImage, ManualTextureViews};
use bevy::render::view::{ExtractedView, ExtractedWindow, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::ui_render::{TransparentUi, UiCameraView, UiViewTarget, ui_pass};

/// On a camera whose picture nothing else reads or changes: no effect, no prepass overlay, no
/// wireframe. Those with the same target share the antialiasing, and come before any other camera.
#[derive(Clone, Component, Copy, Default, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct Direct;

pub fn plugin(app: &mut App) {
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
                    draw_views.run_if(is_direct),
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

type Sharing<'w, 's, D> = Query<'w, 's, (Entity, &'static ExtractedCamera, D), With<Direct>>;

/// The cameras of a target, from the bottom to the top. The last one draws for all of them, because
/// the samples of the target are merged as a whole, and because Bevy places the objects of each view
/// when its turn comes.
fn on_target<'a, D>(
    target: Option<&NormalizedRenderTarget>,
    cameras: impl Iterator<Item = (Entity, &'a ExtractedCamera, D)>,
) -> Vec<(Entity, &'a ExtractedCamera, D)> {
    let mut cameras: Vec<_> = cameras
        .filter(|(_, camera, _)| camera.target.as_ref() == target)
        .collect();
    cameras.sort_unstable_by_key(|(_, camera, _)| camera.sorted_camera_index_for_target);
    cameras
}

/// Keeps what comes next in the part of the target that a camera has.
fn enter(pass: &mut TrackedRenderPass, camera: &ExtractedCamera) {
    if let Some(viewport) = &camera.viewport {
        pass.set_camera_viewport(viewport);
    } else if let Some(size) = camera.physical_target_size {
        let size = size.as_vec2();
        pass.set_viewport(0.0, 0.0, size.x, size.y, 0.0, 1.0);
    }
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

/// What Bevy has listed for each view.
#[derive(SystemParam)]
struct Objects<'w> {
    opaque: Res<'w, ViewBinnedRenderPhases<Opaque3d>>,
    masked: Res<'w, ViewBinnedRenderPhases<AlphaMask3d>>,
    transparent: Res<'w, ViewSortedRenderPhases<Transparent3d>>,
}

fn draw_views(
    world: &World,
    current: ViewQuery<(&ExtractedCamera, &ViewTarget, &ViewDepthStencilTexture)>,
    sharing: Sharing<&'static ExtractedView>,
    objects: Objects,
    clear: Res<ClearColor>,
    mut context: RenderContext,
) {
    let current_view = current.entity();
    let (camera, target, depth) = current.into_inner();
    let mut views = on_target(camera.target.as_ref(), sharing.iter());
    // A camera that only shows an interface has none.
    views.retain(|(.., view)| objects.opaque.contains_key(&view.retained_view_entity));
    let is_last = views.last().is_some_and(|(view, ..)| *view == current_view);
    if !is_last || !has_its_format(target) {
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
        label: Some("views"),
        color_attachments: &[Some(color)],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Discard)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let span = recorder
        .as_deref()
        .map(|recorder| recorder.pass_span(&mut pass, "views"));
    for (entity, camera, view) in views {
        let id = &view.retained_view_entity;
        let (Some(opaque), Some(masked), Some(transparent)) = (
            objects.opaque.get(id),
            objects.masked.get(id),
            objects.transparent.get(id),
        ) else {
            continue;
        };
        enter(&mut pass, camera);
        // The depth of the scenery is among the masked objects, and saves lighting what it hides.
        let drawn = masked
            .render(&mut pass, world, entity)
            .and_then(|()| opaque.render(&mut pass, world, entity))
            .and_then(|()| transparent.render(&mut pass, world, entity));
        if let Err(error) = drawn {
            error!("a view was not drawn: {error:?}");
        }
    }
    if let Some(span) = span {
        span.end(&mut pass);
    }
}

fn draw_ui(
    world: &World,
    current: ViewQuery<(&ExtractedCamera, &ViewTarget)>,
    sharing: Sharing<&'static UiCameraView>,
    interfaces: Query<&ExtractedView, With<UiViewTarget>>,
    phases: Res<ViewSortedRenderPhases<TransparentUi>>,
    clear: Res<ClearColor>,
    mut context: RenderContext,
) {
    let current_view = current.entity();
    let (camera, target) = current.into_inner();
    let shown = on_target(camera.target.as_ref(), sharing.iter());
    let is_last = shown.last().is_some_and(|(view, ..)| *view == current_view);
    let shown: Vec<_> = shown
        .into_iter()
        .filter_map(|(_, camera, &UiCameraView(entity))| {
            let view = interfaces.get(entity).ok()?;
            let phase = phases.get(&view.retained_view_entity)?;
            (!phase.items.is_empty()).then_some((camera, entity, phase))
        })
        .collect();
    if !is_last || !has_its_format(target) || (target.needs_present() && shown.is_empty()) {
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
    for (camera, entity, phase) in shown {
        enter(&mut pass, camera);
        if let Err(error) = phase.render(&mut pass, world, entity) {
            error!("the interface was not drawn: {error:?}");
        }
    }
    if let Some(span) = span {
        span.end(&mut pass);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeSet;
    use std::time::{Duration, Instant};

    use bevy::app::PluginGroupBuilder;
    use bevy::camera::Viewport;
    use bevy::diagnostic::DiagnosticsStore;
    use bevy::gilrs::GilrsPlugin;
    use bevy::log::LogPlugin;
    use bevy::render::camera::extract_cameras;
    use bevy::render::diagnostic::RenderDiagnosticsPlugin;
    use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
    use bevy::render::gpu_readback::{Readback, ReadbackComplete};
    use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
    use bevy::render::render_resource::{PipelineCache, PollType, TextureFormat, TextureUsages};
    use bevy::render::renderer::RenderDevice;
    use bevy::render::sync_world::RenderEntity;
    use bevy::render::view::prepare_windows;
    use bevy::render::{Extract, ExtractSchedule, RenderPlugin};
    use bevy::window::ExitCondition;
    use bevy::winit::WinitPlugin;

    use super::*;
    use crate::engine;
    use crate::sunlight;
    use crate::views::lens;

    /// Rows of this many pixels are read back without padding.
    pub(crate) const SIDE: u32 = 64;
    const CLEAR: Color = Color::srgb(0.2, 0.4, 0.7);
    /// Those drawn while the objects turn, before the picture.
    const TURNS: usize = 3;
    /// A pipeline can ask for another one a few frames later.
    const QUIET: usize = 3;
    /// Only ends a test that is stuck: Windows takes over a minute in the CI.
    pub(crate) const PATIENCE: Duration = Duration::from_secs(300);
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

    #[derive(Resource)]
    struct Started;

    pub(crate) struct Shot {
        pub(crate) pixels: Vec<u8>,
        /// Among those that tell who drew.
        pub(crate) passes: Vec<&'static str>,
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

    /// Without a window to wait for, frames pile up in memory on a slow renderer.
    fn wait(device: Res<RenderDevice>) {
        device
            .poll(PollType::wait_indefinitely())
            .expect("the frame is drawn");
    }

    /// These plugins, without a window on the screen.
    pub(crate) fn unseen(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
        unseen_of(UVec2::splat(SIDE), plugins)
    }

    fn unseen_of(size: UVec2, plugins: PluginGroupBuilder) -> PluginGroupBuilder {
        plugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    resolution: size.into(),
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
            .disable::<PipelinedRenderingPlugin>()
    }

    pub(crate) fn shoot(way: Way, scene: impl FnOnce(&mut World)) -> Shot {
        let mut app = studio(match way {
            Way::Bevy => DefaultPlugins.build(),
            Way::Unmarked | Way::Direct => engine::plugins(),
        });
        app.add_plugins(sunlight::plugin);
        if !matches!(way, Way::Bevy) {
            app.add_plugins(plugin);
        }
        app.finish();
        app.cleanup();
        let world = app.world_mut();
        scene(world);
        if matches!(way, Way::Unmarked) {
            let mut marked = world.query_filtered::<Entity, With<Direct>>();
            for camera in marked.iter(world).collect::<Vec<_>>() {
                world.entity_mut(camera).remove::<Direct>();
            }
        }
        develop(&mut app)
    }

    /// A game whose window is a picture.
    pub(crate) fn studio(plugins: PluginGroupBuilder) -> App {
        studio_of(UVec2::splat(SIDE), plugins)
    }

    /// The width is a multiple of [`SIDE`].
    pub(crate) fn studio_of(size: UVec2, plugins: PluginGroupBuilder) -> App {
        let mut app = App::new();
        app.add_plugins(unseen_of(size, plugins))
            .add_plugins((
                RenderDiagnosticsPlugin,
                ExtractResourcePlugin::<Shown>::default(),
            ))
            .insert_resource(ClearColor(CLEAR))
            .init_resource::<Read>()
            .add_systems(Update, turn.run_if(resource_exists::<Started>));
        app.sub_app_mut(RenderApp)
            .add_systems(ExtractSchedule, open_window.before(extract_cameras))
            .add_systems(
                Render,
                (
                    fill_window
                        .in_set(RenderSystems::PrepareViews)
                        .before(prepare_windows),
                    wait.in_set(RenderSystems::PostCleanup),
                ),
            );
        // The format of most windows, while Bevy draws in another one.
        let mut shown =
            Image::new_target_texture(size.x, size.y, TextureFormat::Bgra8UnormSrgb, None);
        shown.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let world = app.world_mut();
        let shown = world.resource_mut::<Assets<Image>>().add(shown);
        world.insert_resource(Shown(shown));
        app
    }

    /// What the window of a [`studio`] shows once everything is there.
    pub(crate) fn develop(app: &mut App) -> Shot {
        let start = Instant::now();
        let mut quiet = 0;
        while quiet < QUIET {
            assert!(start.elapsed() < PATIENCE, "a shader does not load");
            app.update();
            let pipelines = app.sub_app(RenderApp).world().resource::<PipelineCache>();
            let is_waiting = pipelines.waiting_pipelines().next().is_some();
            quiet = if is_waiting { 0 } else { quiet + 1 };
        }
        app.insert_resource(Started);
        for _ in 0..TURNS {
            app.update();
        }
        let pixels = snap(app);
        let times = app.world().resource::<DiagnosticsStore>();
        let is_timed = |pass: &str| {
            let path = format!("render/{pass}/elapsed_cpu");
            times.iter().any(|time| time.path().as_str() == path)
        };
        let mut passes = vec!["main_opaque_pass_3d", "views", "ui", "upscaling"];
        passes.retain(|pass| is_timed(pass));
        Shot { pixels, passes }
    }

    /// The very next frame.
    pub(crate) fn snap(app: &mut App) -> Vec<u8> {
        let start = Instant::now();
        let world = app.world_mut();
        world.resource_mut::<Read>().0.clear();
        let shown = world.resource::<Shown>().0.clone();
        let mut reader = world.spawn(Readback::texture(shown));
        reader.observe(|read: On<ReadbackComplete>, mut first: ResMut<Read>| {
            if first.0.is_empty() {
                first.0.clone_from(&read.data);
            }
        });
        let reader = reader.id();
        while app.world().resource::<Read>().0.is_empty() {
            assert!(start.elapsed() < PATIENCE, "the picture is not read back");
            app.update();
        }
        app.world_mut().despawn(reader);
        app.world().resource::<Read>().0.clone()
    }

    #[track_caller]
    pub(crate) fn compare(a: &Shot, b: &Shot) {
        assert_eq!(a.pixels.len(), b.pixels.len());
        let pixels = a.pixels.chunks(4).zip(b.pixels.chunks(4)).enumerate();
        let away = |(a, b): (&u8, &u8)| a.abs_diff(*b) > ROUNDING;
        let away: Vec<_> = pixels
            .filter(|(_, (a, b))| a.iter().zip(*b).any(away))
            .collect();
        let first = &away[..away.len().min(8)];
        assert!(away.is_empty(), "{} pixels differ: {first:?}", away.len());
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

    /// Turns a little in every frame, once everything is loaded.
    #[derive(Component)]
    struct Turning;

    fn turn(mut turning: Query<&mut Transform, With<Turning>>) {
        for mut at in &mut turning {
            at.rotate_y(0.3);
        }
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
                Turning,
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
        check(|world| _ = view(world), &["views"]);
    }

    #[test]
    fn a_view_without_antialiasing_looks_as_bevy_draws_it() {
        let scene = |world: &mut World| {
            let camera = view(world);
            world.entity_mut(camera).insert(Msaa::Off);
        };
        check(scene, &["views"]);
    }

    #[test]
    fn the_interface_is_drawn_over_a_view() {
        check(labelled_view, &["views", "ui"]);
    }

    fn beside(world: &mut World, camera: Entity, column: u32) {
        let mut camera = world.entity_mut(camera);
        camera.insert(Camera {
            order: column as isize,
            viewport: Some(Viewport {
                physical_position: uvec2(column * SIDE / 2, 0),
                physical_size: uvec2(SIDE / 2, SIDE),
                ..default()
            }),
            ..default()
        });
    }

    fn split(world: &mut World) {
        let left = view(world);
        beside(world, left, 0);
        let at = Transform::from_xyz(1.5, 1.5, 3.0).looking_at(Vec3::ZERO, Vec3::Y);
        let right = world.spawn((lens(), Direct, at)).id();
        beside(world, right, 1);
        label(world, left);
        label(world, right);
    }

    #[test]
    fn views_side_by_side_are_drawn_in_one_pass_as_they_are_now() {
        check(split, &["views", "ui"]);
    }

    #[test]
    fn a_camera_without_a_view_shows_its_interface_over_the_views() {
        let scene = |world: &mut World| {
            split(world);
            let order = Camera {
                order: 2,
                clear_color: ClearColorConfig::None,
                ..default()
            };
            let above = world.spawn((Camera2d, Msaa::Off, Direct, order)).id();
            label(world, above);
        };
        let shot = shoot(Way::Direct, scene);
        let split = shoot(Way::Direct, split);
        let changed = |x: u32, y: u32| {
            let at = ((y * SIDE + x) * 4) as usize;
            shot.pixels[at..at + 4] != split.pixels[at..at + 4]
        };
        assert_eq!(shot.passes, ["views", "ui"]);
        assert!(changed(SIDE / 2 - 2, 2));
        assert!((SIDE / 2..SIDE).all(|x| !changed(x, SIDE - 1)));
    }

    #[test]
    fn a_camera_that_does_not_ask_is_left_to_bevy() {
        let unmarked = shoot(Way::Unmarked, labelled_view);
        assert_eq!(unmarked.passes, ["main_opaque_pass_3d", "ui", "upscaling"]);
        compare(&unmarked, &shoot(Way::Bevy, labelled_view));
    }
}
