//! Lines drawn in the views, over the scenery.

use std::collections::VecDeque;

use bevy::camera::visibility::RenderLayers;
use bevy::color::Color;
use bevy::prelude::*;
use input::DriveInput;
use sim::{Body, Event, Ground, KART_RADIUS, KartId, Race, TICKS_PER_SECOND, WHEELS};
use track::VERGE;

use super::control::Inspected;
use super::metrics::Cost;
use super::preferences::{Preferences, Views};
use super::telemetry::Telemetry;
use super::tool::{Kind, Tool};
use super::windows::{view_of, visible};
use crate::race::{Driving, Happened, Inputs, input_of};
use crate::views::View;

/// Above the road, so that lines are not hidden in it.
const LIFT: f32 = 0.06;
/// Metres drawn for 1 m/s, then for 1 m/s².
const SPEED: f32 = 0.2;
const FORCE: f32 = 0.1;
/// Around a kart, for what covers the whole track.
const NEAR: f32 = 120.0;
/// Seconds.
const CONTACT: f32 = 1.0;
const TRAIL: f32 = 10.0;
/// In ticks.
const AHEAD: u32 = TICKS_PER_SECOND;
const PREDICT_EVERY: usize = 6;

const ONLY_INSPECTED: usize = 20;

#[derive(Default, Reflect, GizmoConfigGroup)]
struct DebugLines;

type Lines<'w, 's> = Gizmos<'w, 's, DebugLines>;

pub(super) fn plugin(app: &mut App) {
    let while_racing = |tool| visible(tool).and_then(resource_exists::<Driving>);
    app.init_gizmo_group::<DebugLines>()
        .init_resource::<Contacts>()
        .add_systems(Startup, |mut store: ResMut<GizmoConfigStore>| {
            let (config, _) = store.config_mut::<DebugLines>();
            config.depth_bias = -1.0;
        })
        .add_systems(Update, choose_views.run_if(resource_exists::<Driving>))
        .add_systems(
            Update,
            (
                colliders.run_if(while_racing(Tool::Colliders)),
                edges.run_if(while_racing(Tool::Edges)),
                centre_line.run_if(while_racing(Tool::CentreLine)),
                surface.run_if(while_racing(Tool::Surface)),
                grid.run_if(while_racing(Tool::Grid)),
                pads.run_if(while_racing(Tool::Pads)),
                boxes.run_if(while_racing(Tool::Boxes)),
                fall_limit.run_if(while_racing(Tool::FallLimit)),
                distances.run_if(while_racing(Tool::Distances)),
            ),
        )
        .add_systems(
            Update,
            (
                velocity.run_if(while_racing(Tool::Velocity)),
                forces.run_if(while_racing(Tool::Forces)),
                balance.run_if(while_racing(Tool::Balance)),
                contacts.run_if(while_racing(Tool::Contacts)),
                ticks.run_if(while_racing(Tool::Ticks)),
                trail.run_if(while_racing(Tool::Trail)),
                prediction.run_if(while_racing(Tool::Prediction)),
            ),
        );
    debug_assert!(
        Tool::ALL
            .iter()
            .filter(|t| matches!(t.describe().kind, Kind::Drawing(_)))
            .count()
            == 16,
        "each drawing has its system above"
    );
}

/// Draws in the view of the inspected kart only, when asked.
fn choose_views(
    mut commands: Commands,
    preferences: Res<Preferences>,
    inspected: Res<Inspected>,
    driving: Res<Driving>,
    views: Query<(Entity, &View)>,
    mut store: ResMut<GizmoConfigStore>,
    mut chosen: Local<Option<Entity>>,
) {
    let kart = inspected.among(driving.race());
    let wanted = match preferences.views {
        Views::All => None,
        Views::Inspected => kart.and_then(|kart| view_of(&views, kart)),
    };
    if *chosen == wanted {
        return;
    }
    if let Some(mut before) = chosen.and_then(|view| commands.get_entity(view).ok()) {
        before.remove::<RenderLayers>();
    }
    let layers = match wanted {
        Some(view) => {
            commands
                .entity(view)
                .insert(RenderLayers::from_layers(&[0, ONLY_INSPECTED]));
            RenderLayers::layer(ONLY_INSPECTED)
        }
        None => RenderLayers::default(),
    };
    store.config_mut::<DebugLines>().0.render_layers = layers;
    *chosen = wanted;
}

/// What every drawing needs.
#[derive(bevy::ecs::system::SystemParam)]
struct Scene<'w> {
    driving: Res<'w, Driving>,
    fixed: Res<'w, Time<Fixed>>,
    preferences: Res<'w, Preferences>,
    inspected: Res<'w, Inspected>,
    cost: Res<'w, Cost>,
}

impl Scene<'_> {
    fn color(&self, tool: Tool) -> Color {
        let [r, g, b] = self.preferences.look(tool).color;
        Color::srgb_u8(r, g, b)
    }

    fn race(&self) -> &Race {
        self.driving.race()
    }

    /// The karts where the picture shows them.
    fn bodies(&self) -> impl Iterator<Item = (KartId, Body)> {
        let all = self.driving.between(self.fixed.overstep_fraction());
        all.into_iter().map(|(id, _, body)| (id, body))
    }

    fn inspected(&self) -> Option<(KartId, Body)> {
        let kart = self.inspected.among(self.race())?;
        self.bodies().find(|(id, _)| *id == kart)
    }

    fn is_near(&self, point: Vec3) -> bool {
        self.race()
            .karts()
            .any(|(_, kart)| kart.body().position.distance(point) < NEAR)
    }
}

fn colliders(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Colliders);
    for (id, body) in scene.bodies() {
        for ball in scene.race().chassis_of(id).balls() {
            let at = body.position + body.orientation * ball.at;
            lines.sphere(at, ball.radius, color).resolution(24);
        }
    }
}

fn edges(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Edges);
    let track = scene.race().track();
    let samples = track.samples();
    // Every second metre is enough to follow a turn.
    let ends = samples.iter().step_by(4);
    let next = ends
        .clone()
        .skip(1)
        .chain(track.closing().and(samples.first()));
    for (from, to) in ends
        .zip(next)
        .filter(|(from, _)| scene.is_near(from.position))
    {
        for side in [-1.0, 1.0] {
            for (beyond, color) in [(0.0, color), (VERGE, color.with_alpha(0.5))] {
                let at =
                    |s: &track::Sample| s.across(side * (s.half_width + beyond)) + s.up() * LIFT;
                lines.line(at(from), at(to), color);
            }
        }
    }
}

fn centre_line(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::CentreLine);
    let track = scene.race().track();
    let samples = track.samples();
    let next = samples
        .iter()
        .skip(1)
        .chain(track.closing().and(samples.first()));
    for (from, to) in samples.iter().zip(next) {
        if scene.is_near(from.position) {
            let up = from.up() * LIFT;
            lines.line(from.position + up, to.position + up, color);
            lines.line(from.across(-0.15) + up, from.across(0.15) + up, color);
        }
    }
    for distance in (0..track.length() as u32).step_by(25) {
        let road = track.at(distance as f32);
        if scene.is_near(road.position) {
            let facing = Transform::from_translation(road.position + road.up() * 1.2)
                .looking_to(road.forward, road.up());
            lines.text(
                facing.to_isometry(),
                &distance.to_string(),
                0.7,
                Vec2::ZERO,
                color,
            );
        }
    }
}

fn surface(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Surface);
    for (_, kart) in scene.race().karts() {
        let road = scene.race().track().at(kart.progress().spot());
        let from = road.position + road.up() * LIFT;
        lines.arrow(from, from + road.forward * 2.0, color);
        lines.arrow(
            from,
            from + road.right * road.half_width,
            color.with_alpha(0.6),
        );
        lines.arrow(from, from + road.up() * 1.5, color.lighter(0.2));
    }
}

fn grid(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Grid);
    let track = scene.race().track();
    for spot in track.grid() {
        let at = spot.position + spot.up() * LIFT;
        lines.circle(lying(at, spot.up()), KART_RADIUS, color);
        lines.arrow(at, at + spot.forward * 1.2, color);
    }
    let line = track.at(0.0);
    let up = line.up() * LIFT;
    let ends = [-1.0, 1.0].map(|side| line.across(side * line.half_width) + up);
    lines.line(ends[0], ends[1], color);
}

fn pads(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Pads);
    let reach = scene.race().tuning().pad_reach;
    for pad in scene.race().track().boost_pads() {
        lines.sphere(pad.position, reach, color).resolution(24);
    }
}

fn boxes(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Boxes);
    for at in scene.race().track().item_boxes() {
        lines.cube(Transform::from_translation(*at), color);
    }
}

fn fall_limit(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::FallLimit);
    let fall = scene.race().tuning().fall;
    let samples = scene.race().track().samples();
    for road in samples
        .iter()
        .step_by(8)
        .filter(|s| scene.is_near(s.position))
    {
        let below = road.up() * -fall;
        let ends = [-1.0, 1.0].map(|side| road.across(side * (road.half_width + VERGE)));
        lines.line(ends[0] + below, ends[1] + below, color);
        lines.line(ends[0], ends[0] + below, color.with_alpha(0.3));
        lines.line(ends[1], ends[1] + below, color.with_alpha(0.3));
    }
}

fn distances(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Distances);
    let Some((id, from)) = scene.inspected() else {
        return;
    };
    for (_, to) in scene.bodies().filter(|(other, _)| *other != id) {
        let (a, b) = (from.position + Vec3::Y, to.position + Vec3::Y);
        lines.line(a, b, color);
        let facing = Transform::from_translation(b + Vec3::Y * 0.8)
            .looking_to(b - a, Vec3::Y)
            .to_isometry();
        let text = format!("{:.1} m", a.distance(b));
        lines.text(facing, &text, 0.6, Vec2::ZERO, color);
    }
}

fn velocity(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Velocity);
    for (_, body) in scene.bodies() {
        let from = body.position + Vec3::Y * 0.4;
        lines.arrow(from, from + body.velocity * SPEED, color);
        lines.line(from, from + body.facing() * 3.0, color.with_alpha(0.4));
    }
}

fn forces(scene: Scene, inputs: Res<Inputs>, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Forces);
    for (id, _) in scene.bodies() {
        let input = input_of(&scene.driving, &inputs, id);
        let Some(forces) = scene.race().forces(id, input) else {
            continue;
        };
        for wheel in forces.wheels.iter().flatten() {
            let color = match wheel.ground {
                Ground::Road => color,
                Ground::Verge => color.lighter(0.2),
            };
            let held = wheel.force.project_onto(forces.right)
                + forces.forward * wheel.force.dot(forces.forward);
            lines.arrow(wheel.at, wheel.at + held * WHEELS as f32 * FORCE, color);
            let up = Vec3::Y * wheel.load * WHEELS as f32 * FORCE;
            lines.arrow(wheel.at, wheel.at + up, color.with_alpha(0.5));
        }
    }
}

fn balance(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Balance);
    for (id, body) in scene.bodies() {
        let chassis = scene.race().chassis_of(id);
        let on_kart = |at: Vec3| body.position + body.orientation * at;
        let centre = on_kart(chassis.centre_of_gravity);
        lines.sphere(centre, 0.12, color).resolution(16);
        lines.line(
            centre,
            centre - Vec3::Y * chassis.centre_of_gravity.y,
            color,
        );
        let [front_left, front_right, rear_left, rear_right] =
            chassis.wheels.map(|wheel| on_kart(wheel.at));
        lines.linestrip(
            [front_left, front_right, rear_right, rear_left, front_left],
            color.with_alpha(0.6),
        );
    }
}

#[derive(Default, Resource)]
struct Contacts(VecDeque<(f32, Vec3, Vec3)>);

fn contacts(
    scene: Scene,
    mut happened: MessageReader<Happened>,
    mut kept: ResMut<Contacts>,
    mut lines: Lines,
) {
    let _cost = scene.cost.measure();
    for event in happened.read() {
        if let Event::Contact {
            karts,
            normal,
            speed,
        } = event.event
            && let Some(kart) = scene.race().kart(karts[0])
        {
            let at = kart.body().position + normal * KART_RADIUS;
            kept.0
                .push_back((event.clock, at, normal * speed.max(1.0) * SPEED));
        }
    }
    let now = scene.race().clock();
    kept.0
        .retain(|(at, ..)| (0.0..CONTACT).contains(&(now - at)));
    let color = scene.color(Tool::Contacts);
    for (_, at, normal) in &kept.0 {
        lines.sphere(*at, 0.12, color).resolution(8);
        lines.arrow(*at, at + normal, color);
        lines.arrow(*at, at - normal, color);
    }
}

fn ticks(scene: Scene, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Ticks);
    let before = scene.driving.previous().karts();
    for ((_, from), (_, to)) in before.zip(scene.race().karts()) {
        for (body, color) in [(from.body(), color.with_alpha(0.4)), (to.body(), color)] {
            let at = Transform::from_translation(body.position + Vec3::Y * 0.4)
                .with_rotation(body.orientation)
                .with_scale(Vec3::new(1.4, 0.8, 2.2));
            lines.cube(at, color);
        }
    }
}

fn trail(scene: Scene, telemetry: Res<Telemetry>, mut lines: Lines) {
    let _cost = scene.cost.measure();
    let color = scene.color(Tool::Trail);
    let now = scene.race().clock();
    let samples = telemetry.samples();
    let from = samples.partition_point(|s| s.clock < now - TRAIL);
    let to = samples.partition_point(|s| s.clock <= now);
    let points = samples[from..to].iter().step_by(4);
    lines.linestrip(points.map(|s| s.position + Vec3::Y * LIFT), color);
}

/// Runs a copy of the race, again only every few ticks.
fn prediction(
    scene: Scene,
    inputs: Res<Inputs>,
    mut read: Local<Option<(usize, KartId, Vec<Vec3>)>>,
    mut lines: Lines,
) {
    let _cost = scene.cost.measure();
    let Some(kart) = scene.inspected.among(scene.race()) else {
        return;
    };
    let tick = scene.driving.tick();
    let fresh = |(at, of, _): &(usize, KartId, _)| *of == kart && at.abs_diff(tick) < PREDICT_EVERY;
    if !read.as_ref().is_some_and(fresh) {
        let mut race = scene.race().clone();
        let held: Vec<DriveInput> = race
            .grid()
            .karts()
            .map(|id| input_of(&scene.driving, &inputs, id))
            .collect();
        let mut path = Vec::new();
        for step in 0..AHEAD {
            race.step(|id| held[id.index()]);
            if step % 4 == 3 {
                path.extend(race.kart(kart).map(|k| k.body().position));
            }
        }
        *read = Some((tick, kart, path));
    }
    let color = scene.color(Tool::Prediction);
    if let Some((.., path)) = &*read {
        lines.linestrip(path.iter().map(|p| *p + Vec3::Y * LIFT), color);
        if let Some(end) = path.last() {
            lines.sphere(*end, KART_RADIUS, color).resolution(16);
        }
    }
}

/// A circle on the ground.
fn lying(at: Vec3, up: Vec3) -> Isometry3d {
    Isometry3d::new(at, Quat::from_rotation_arc(Vec3::Z, up))
}
