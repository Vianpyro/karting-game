//! Throwaway benchmark for ADR-0007.
//! Usage: render-spike VIEWS SCALE SHADOWS SECONDS WIDTHxHEIGHT QUEUED [SCREENSHOT]
//! QUEUED is the number of frames the GPU may lag behind: 0 waits for each frame, 1 is a window.
//! SHADOWS is `disc` (the decision) or `maps` (the rejected option).

use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::app::ScheduleRunnerPlugin;
use bevy::camera::{RenderTarget, Viewport};
use bevy::light::CascadeShadowConfigBuilder;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::render_resource::{PollType, TextureFormat};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

const KARTS: usize = 10;
const WARM_UP: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq)]
enum Shadows {
    Disc,
    Maps,
}

#[derive(Resource, Clone)]
struct Config {
    views: usize,
    scale: f32,
    shadows: Shadows,
    measured: Duration,
    output: UVec2,
    queued: u64,
    screenshot: Option<String>,
}

#[derive(Resource, Clone, Default)]
struct GpuWaits(Arc<Mutex<Vec<f32>>>);

#[derive(Resource)]
struct Queued(u64);

#[derive(Resource)]
struct Output(Handle<Image>);

#[derive(Resource, Default)]
struct Samples {
    started: Option<Instant>,
    last: Option<Instant>,
    frames: Vec<f32>,
    finished: Option<Instant>,
}

#[derive(Component)]
struct Kart(usize);

#[derive(Component)]
struct Follow(usize);

#[derive(Component)]
struct Puff(usize);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = Config {
        views: args[0].parse().unwrap(),
        scale: args[1].parse().unwrap(),
        shadows: match args[2].as_str() {
            "disc" => Shadows::Disc,
            "maps" => Shadows::Maps,
            other => panic!("unknown shadows {other}"),
        },
        measured: Duration::from_secs(args[3].parse().unwrap()),
        output: {
            let (w, h) = args[4].split_once('x').unwrap();
            UVec2::new(w.parse().unwrap(), h.parse().unwrap())
        },
        queued: args[5].parse().unwrap(),
        screenshot: args.get(6).cloned(),
    };
    let waits = GpuWaits::default();
    let queued = Queued(config.queued);

    let mut app = App::new();
    app.insert_resource(ClearColor(Color::srgb(0.55, 0.75, 0.9)))
        .insert_resource(config)
        .insert_resource(waits.clone())
        .init_resource::<Samples>()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::ZERO))
        .add_systems(Startup, setup)
        .add_systems(Update, (drive, follow, puff).chain())
        .add_systems(Last, measure);
    app.sub_app_mut(RenderApp)
        .insert_resource(waits)
        .insert_resource(queued)
        .add_systems(
            Render,
            wait_for_gpu
                .after(RenderSystems::Render)
                .before(RenderSystems::Cleanup),
        );
    app.run();
}

// Without a window nothing limits queued frames, so this does.
fn wait_for_gpu(
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    waits: Res<GpuWaits>,
    limit: Res<Queued>,
    mut submitted: Local<u64>,
    done: Local<Arc<AtomicU64>>,
) {
    let start = Instant::now();
    *submitted += 1;
    let counter = done.clone();
    queue.on_submitted_work_done(move || {
        counter.fetch_add(1, Ordering::Release);
    });
    while *submitted - done.load(Ordering::Acquire) > limit.0 {
        device.poll(PollType::Poll).unwrap();
        std::hint::spin_loop();
    }
    waits
        .0
        .lock()
        .unwrap()
        .push(start.elapsed().as_secs_f32() * 1e3);
}

fn track(angle: f32) -> Vec3 {
    let r = 1.0 + 0.18 * (3.0 * angle).sin() + 0.08 * (5.0 * angle).cos();
    Vec3::new(
        90.0 * r * angle.cos(),
        3.0 + 3.0 * (2.0 * angle).sin(),
        60.0 * r * angle.sin(),
    )
}

fn frame(angle: f32) -> Transform {
    let here = track(angle);
    Transform::from_translation(here).looking_at(track(angle + 0.01), Vec3::Y)
}

fn tinted(mut mesh: Mesh, base: Color) -> Mesh {
    let base = base.to_linear();
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        unreachable!()
    };
    let colors: Vec<[f32; 4]> = positions
        .iter()
        .map(|p| {
            let light = 0.7 + 0.3 * (p[1] * 0.8).clamp(-1.0, 1.0);
            [base.red * light, base.green * light, base.blue * light, 1.0]
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh
}

fn grid(views: usize) -> UVec2 {
    match views {
        1 => UVec2::new(1, 1),
        2 => UVec2::new(2, 1),
        3..=4 => UVec2::new(2, 2),
        5..=6 => UVec2::new(3, 2),
        7..=9 => UVec2::new(3, 3),
        10 => UVec2::new(4, 3),
        _ => panic!("1 to 10 views"),
    }
}

fn setup(
    mut commands: Commands,
    config: Res<Config>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut triangles = 0;
    let mut count = |mesh: &Mesh, copies: usize| {
        triangles += mesh.indices().map_or(mesh.count_vertices(), |i| i.len()) / 3 * copies;
    };

    let painted: Vec<_> = (0..10)
        .map(|i| {
            materials.add(StandardMaterial {
                perceptual_roughness: 0.4 + 0.05 * i as f32,
                ..default()
            })
        })
        .collect();

    let floor = tinted(
        Plane3d::default()
            .mesh()
            .size(400.0, 400.0)
            .subdivisions(60)
            .build(),
        Color::srgb(0.75, 0.6, 0.42),
    );
    count(&floor, 1);
    commands.spawn((
        Mesh3d(meshes.add(floor)),
        MeshMaterial3d(painted[0].clone()),
    ));

    let slab = tinted(
        Cuboid::new(12.0, 0.3, 2.2).mesh().build(),
        Color::srgb(0.35, 0.36, 0.42),
    );
    count(&slab, 400);
    let slab = meshes.add(slab);
    for i in 0..400 {
        let mut at = frame(i as f32 / 400.0 * TAU);
        at.translation.y -= 0.2;
        commands.spawn((Mesh3d(slab.clone()), MeshMaterial3d(painted[1].clone()), at));
    }

    // 40 distinct props, 640 instances, about 400 triangles each.
    let props: Vec<_> = (0..40)
        .map(|i| {
            let size = 0.8 + 0.15 * (i % 7) as f32;
            let mesh = match i % 4 {
                0 => Torus::new(size * 0.4, size)
                    .mesh()
                    .minor_resolution(10)
                    .major_resolution(20)
                    .build(),
                1 => Cylinder::new(size, 2.0 * size)
                    .mesh()
                    .resolution(100)
                    .build(),
                2 => Capsule3d::new(size * 0.6, size)
                    .mesh()
                    .longitudes(18)
                    .latitudes(12)
                    .build(),
                _ => Sphere::new(size).mesh().uv(20, 11),
            };
            let mesh = tinted(mesh, Color::hsl(i as f32 * 47.0 % 360.0, 0.6, 0.55));
            count(&mesh, 16);
            meshes.add(mesh)
        })
        .collect();
    for i in 0..640 {
        let angle = i as f32 / 640.0 * TAU;
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let mut at = frame(angle);
        at.translation += at.right() * side * (8.0 + (i * 7 % 13) as f32);
        commands.spawn((
            Mesh3d(props[i * 17 % 40].clone()),
            MeshMaterial3d(painted[2 + i % 8].clone()),
            at,
        ));
    }

    let disc = meshes.add(Circle::new(1.3));
    let shadow = materials.add(StandardMaterial {
        base_color: Color::srgba(0.0, 0.0, 0.0, 0.45),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let smoke = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.35),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let puff_mesh = meshes.add(Circle::new(0.35));

    for k in 0..KARTS {
        let hue = k as f32 * 36.0;
        let body = tinted(
            Capsule3d::new(0.5, 1.2)
                .mesh()
                .longitudes(24)
                .latitudes(16)
                .build(),
            Color::hsl(hue, 0.85, 0.5),
        );
        let head = tinted(
            Sphere::new(0.4).mesh().uv(24, 16),
            Color::hsl(hue, 0.4, 0.8),
        );
        let wheel = tinted(
            Torus::new(0.15, 0.35)
                .mesh()
                .minor_resolution(10)
                .major_resolution(20)
                .build(),
            Color::srgb(0.1, 0.1, 0.12),
        );
        count(&body, 1);
        count(&head, 1);
        count(&wheel, 4);
        let wheel = meshes.add(wheel);
        commands
            .spawn((Kart(k), Transform::default(), Visibility::default()))
            .with_children(|kart| {
                kart.spawn((
                    Mesh3d(meshes.add(body)),
                    MeshMaterial3d(painted[2].clone()),
                    Transform::from_xyz(0.0, 0.6, 0.0)
                        .with_rotation(Quat::from_rotation_x(PI / 2.0)),
                ));
                kart.spawn((
                    Mesh3d(meshes.add(head)),
                    MeshMaterial3d(painted[3].clone()),
                    Transform::from_xyz(0.0, 1.4, 0.1),
                ));
                for (x, z) in [(-0.7, -0.8), (0.7, -0.8), (-0.7, 0.8), (0.7, 0.8)] {
                    kart.spawn((
                        Mesh3d(wheel.clone()),
                        MeshMaterial3d(painted[4].clone()),
                        Transform::from_xyz(x, 0.35, z)
                            .with_rotation(Quat::from_rotation_z(PI / 2.0)),
                    ));
                }
                if config.shadows == Shadows::Disc {
                    kart.spawn((
                        Mesh3d(disc.clone()),
                        MeshMaterial3d(shadow.clone()),
                        Transform::from_xyz(0.0, 0.05, 0.0)
                            .with_rotation(Quat::from_rotation_x(-PI / 2.0)),
                    ));
                }
                for p in 0..30 {
                    kart.spawn((
                        Puff(p),
                        Mesh3d(puff_mesh.clone()),
                        MeshMaterial3d(smoke.clone()),
                        Transform::default(),
                    ));
                }
            });
    }

    commands.spawn((
        DirectionalLight {
            illuminance: 9000.0,
            shadow_maps_enabled: config.shadows == Shadows::Maps,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            maximum_distance: 80.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(40.0, 80.0, 30.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let inner = (config.output.as_vec2() * config.scale).as_uvec2();
    let target = |size: UVec2| {
        Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None)
    };
    let views_image = images.add(target(inner));
    let output = images.add(target(config.output));
    commands.insert_resource(Output(output.clone()));

    let cells = grid(config.views);
    let size = inner / cells;
    for v in 0..config.views {
        let cell = UVec2::new(v as u32 % cells.x, v as u32 / cells.x);
        commands.spawn((
            Camera3d::default(),
            Msaa::Sample4,
            RenderTarget::Image(views_image.clone().into()),
            Camera {
                order: v as isize,
                viewport: Some(Viewport {
                    physical_position: cell * size,
                    physical_size: size,
                    ..default()
                }),
                ..default()
            },
            Transform::default(),
            Follow(v),
        ));
    }

    let screen = commands
        .spawn((
            Camera2d,
            Msaa::Off,
            Camera {
                order: 100,
                ..default()
            },
            RenderTarget::Image(output.into()),
        ))
        .id();
    commands
        .spawn((
            UiTargetCamera(screen),
            Node {
                width: percent(100),
                height: percent(100),
                ..default()
            },
            ImageNode::new(views_image),
        ))
        .with_children(|ui| {
            for v in 0..config.views {
                let cell = Vec2::new((v as u32 % cells.x) as f32, (v as u32 / cells.x) as f32);
                ui.spawn((
                    Text::new(format!("{}  LAP 2/3  P{}", v + 1, v + 1)),
                    TextFont {
                        font_size: FontSize::Px(48.0),
                        ..default()
                    },
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(cell.x * 100.0 / cells.x as f32 + 1.0),
                        top: percent(cell.y * 100.0 / cells.y as f32 + 1.0),
                        ..default()
                    },
                ));
            }
        });
    println!("triangles={triangles}");
}

fn drive(time: Res<Time>, mut karts: Query<(&Kart, &mut Transform)>) {
    for (kart, mut at) in &mut karts {
        // Pairs are spread around the lap so that views show different places.
        let angle = time.elapsed_secs() * 0.12
            + (kart.0 / 2) as f32 * TAU / 5.0
            + (kart.0 % 2) as f32 * 0.04;
        *at = frame(angle);
        let side = at.right() * ((kart.0 % 2) as f32 * 3.0 - 1.5);
        at.translation += side;
    }
}

fn follow(
    karts: Query<(&Kart, &Transform), Without<Follow>>,
    mut cameras: Query<(&Follow, &mut Transform)>,
) {
    for (follow, mut camera) in &mut cameras {
        let (_, kart) = karts.iter().find(|(kart, _)| kart.0 == follow.0).unwrap();
        *camera = Transform::from_translation(kart.translation + kart.back() * 6.0 + Vec3::Y * 3.0)
            .looking_at(kart.translation + kart.forward() * 4.0, Vec3::Y);
    }
}

fn puff(time: Res<Time>, mut puffs: Query<(&Puff, &mut Transform)>) {
    for (puff, mut at) in &mut puffs {
        let age = (time.elapsed_secs() * 1.5 + puff.0 as f32 / 30.0).fract();
        let side = if puff.0 % 2 == 0 { 0.7 } else { -0.7 };
        *at = Transform::from_xyz(side, 0.3 + age, 0.9 + 2.5 * age)
            .with_scale(Vec3::splat(0.4 + age));
    }
}

fn measure(
    mut commands: Commands,
    config: Res<Config>,
    waits: Res<GpuWaits>,
    output: Res<Output>,
    mut samples: ResMut<Samples>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = Instant::now();
    let started = *samples.started.get_or_insert(now);
    if let Some(finished) = samples.finished {
        if now - finished > Duration::from_secs(3) {
            exit.write(AppExit::Success);
        }
        return;
    }
    if now - started < WARM_UP {
        waits.0.lock().unwrap().clear();
        samples.last = Some(now);
        return;
    }
    let last = samples.last.replace(now).unwrap();
    samples.frames.push((now - last).as_secs_f32() * 1e3);
    if now - started < WARM_UP + config.measured {
        return;
    }

    let mut frames = std::mem::take(&mut samples.frames);
    frames.sort_by(f32::total_cmp);
    let at = |v: &[f32], q: f32| v[((v.len() - 1) as f32 * q) as usize];
    let mut gpu = std::mem::take(&mut *waits.0.lock().unwrap());
    gpu.sort_by(f32::total_cmp);
    println!(
        "views={} out={} queued={} scale={} shadows={} frames={} p50={:.2} p99={:.2} p999={:.2} max={:.2} ms | over_16.6={} | gpu_wait_p50={:.2} p99={:.2}",
        config.views,
        config.output,
        config.queued,
        config.scale,
        if config.shadows == Shadows::Disc {
            "disc"
        } else {
            "maps"
        },
        frames.len(),
        at(&frames, 0.5),
        at(&frames, 0.99),
        at(&frames, 0.999),
        frames.last().unwrap(),
        frames.iter().filter(|f| **f > 16.6).count(),
        at(&gpu, 0.5),
        at(&gpu, 0.99),
    );
    if let Some(path) = config.screenshot.clone() {
        commands
            .spawn(Screenshot::image(output.0.clone()))
            .observe(save_to_disk(path));
    }
    samples.finished = Some(now);
}
