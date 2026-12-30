import package::sun::{GRID_PLACES, Sun, shown};
import bevy_pbr::render::{
    forward_io::{Vertex, decompress_vertex},
    mesh_functions::{get_tag, get_world_from_local},
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sun: Sun;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var scenery_map: texture_depth_2d;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var closer: sampler_comparison;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var billows: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var repeated: sampler;

/// As in particles.rs.
const SMOKE: u32 = 0;
const SMALL: u32 = 2;
const LARGE: u32 = 3;
const BUBBLE: u32 = 4;

/// Of the ray through a puff.
const STEPS: u32 = 8;
/// How much light a puff stops from one side to the other.
const THICK: f32 = 4.0;
const PALE: vec3<f32> = vec3(0.82, 0.8, 0.78);
/// A camera this close to a puff does not see it, in metres.
const CLOSE: f32 = 1.5;
/// The thinnest that a spark is, as a share of how far it is.
const THIN: f32 = 0.0011;
/// As in toy.wesl.
const BEAM_REACH: f32 = 18.0;
const BEAM_START: f32 = 0.25;
const BEAM_SPREAD: f32 = 0.5;

struct Particle {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    /// Along a spark, then across it, from -1 to 1.
    @location(1) place: vec2<f32>,
    /// Of a puff, then its radius.
    @location(2) @interpolate(flat) middle: vec4<f32>,
    /// What it gets from above, from below, and from the sun.
    @location(3) @interpolate(flat) above: vec3<f32>,
    @location(4) @interpolate(flat) below: vec3<f32>,
    @location(5) @interpolate(flat) sunlight: vec3<f32>,
    /// From 0 to 1, then what tells it apart, from 0 to 1 too.
    @location(6) @interpolate(flat) life: vec2<f32>,
    @location(7) @interpolate(flat) paint: u32,
}

/// The light of the headlights that a puff catches.
@if(NIGHT)
fn beams(at: vec3<f32>) -> f32 {
    if sun.headlights == 0.0 { return 0.0; }
    var light = 0.0;
    for (var kart = 0u; kart < GRID_PLACES; kart++) {
        let along = dot(sun.beam_from_world[kart][2], vec4(at, 1.0));
        if along <= 0.0 || along >= BEAM_REACH { continue; }
        let aside = vec2(
            dot(sun.beam_from_world[kart][0], vec4(at, 1.0)),
            dot(sun.beam_from_world[kart][1], vec4(at, 1.0)),
        );
        let wide = BEAM_START + BEAM_SPREAD * along;
        let inside = saturate(1.0 - dot(aside, aside) / (wide * wide));
        let away = 1.0 - along / BEAM_REACH;
        light += inside * away * away;
    }
    return light;
}
@if(!NIGHT)
fn beams(at: vec3<f32>) -> f32 { return 0.0; }

@vertex
fn vertex(in: Vertex) -> Particle {
    let corner = decompress_vertex(in, in.instance_index).position.xy;
    let model = get_world_from_local(in.instance_index);
    let tag = get_tag(in.instance_index);
    let kart = min(tag >> 19u, GRID_PLACES - 1u);

    var out: Particle;
    out.paint = (tag >> 16u) & 7u;
    out.life = vec2(f32(tag & 255u), f32((tag >> 8u) & 255u)) / 255.0;
    out.place = corner;

    let middle = model[3].xyz;
    let to_eye = view.world_position - middle;
    let away = length(to_eye);
    let facing = to_eye / away;
    let radius = length(model[0].xyz);
    out.middle = vec4(middle, radius);
    if out.paint == SMOKE || out.paint == BUBBLE {
        let right = normalize(cross(vec3(0.0, 1.0, 0.0), facing));
        let up = cross(facing, right);
        // In front of the puff, so that the road does not cut it.
        let front = min(radius, away * 0.4);
        let seen = radius * (away - front) / away * 1.1;
        out.world = middle + facing * front + (right * corner.x + up * corner.y) * seen;
        let on_map = sun.scenery_from_world * vec4(middle + sun.way * 0.1, 1.0);
        let is_sunny = textureSampleCompareLevel(scenery_map, closer, on_map.xy, saturate(on_map.z));
        let open = sun.karts[kart][0].w;
        let lamps = sun.lamps.rgb * max(sun.karts[kart][1].w, 0.0) + sun.beams.rgb * beams(middle) * 0.4;
        out.above = sun.sky.rgb * open + lamps;
        out.below = sun.ground.rgb * open + lamps * 0.7;
        out.sunlight = sun.color.rgb * is_sunny;
    } else {
        let side = normalize(cross(model[0].xyz, facing));
        let wide = max(length(model[1].xyz), away * THIN);
        out.world = middle + model[0].xyz * corner.x + side * corner.y * wide;
    }
    out.position = position_world_to_clip(out.world);
    return out;
}

/// How dense a puff is at a place, from -1 to 1 in each direction. It tears as it gets old.
fn dense(at: vec3<f32>, life: vec2<f32>) -> f32 {
    let round = 1.0 - dot(at, at);
    if round <= 0.0 { return 0.0; }
    let away = vec3(life.y * 7.3, life.y * 3.1 - life.x * 0.12, life.y * 5.7);
    let bumps = textureSampleLevel(billows, repeated, at * 0.36 + away, 0.0).r;
    return smoothstep(0.0, 0.75, round * 1.15 - (1.0 - bumps) * (1.15 + 0.5 * life.x));
}

fn puff(in: Particle) -> vec4<f32> {
    let eye = view.world_position;
    let ray = normalize(in.world - eye);
    let start = eye - in.middle.xyz;
    let radius = in.middle.w;
    let along = dot(start, ray);
    let inside = along * along - dot(start, start) + radius * radius;
    if inside <= 0.0 { discard; }
    let near = max(-along - sqrt(inside), 0.0);
    let step = (-along + sqrt(inside) - near) / f32(STEPS);
    if step <= 0.0 { discard; }
    // Hides the steps: http://www.iryoku.com/next-generation-post-processing-in-call-of-duty-advanced-warfare
    let grain = fract(52.9829189 * fract(dot(in.position.xy, vec2(0.06711056, 0.00583715))));

    let there = smoothstep(0.0, 0.15, in.life.x) * pow(1.0 - in.life.x, 1.4)
        * smoothstep(0.5, CLOSE, length(start));
    var light = vec3(0.0);
    var through = 1.0;
    for (var n = 0u; n < STEPS; n++) {
        let at = (start + ray * (near + step * (f32(n) + grain))) / radius;
        let here = dense(at, in.life);
        if here <= 0.0 { continue; }
        let taken = 1.0 - exp(-here * there * THICK * 0.5 * step / radius);
        let shade = exp(-2.2 * dense(at + sun.way * 0.4, in.life));
        let color = mix(in.below, in.above, saturate(at.y * 0.5 + 0.5)) + in.sunlight * shade * 0.6;
        light += through * taken * PALE * color;
        through *= 1.0 - taken;
    }
    let cover = 1.0 - through;
    if cover < 0.004 { discard; }
    return vec4(shown(light / cover) * cover, cover);
}

/// Thin where it is seen from the front, with the colours of soap on its edge.
fn bubble(in: Particle) -> vec4<f32> {
    let eye = view.world_position;
    let ray = normalize(in.world - eye);
    let start = eye - in.middle.xyz;
    let radius = in.middle.w;
    let along = dot(start, ray);
    let inside = along * along - dot(start, start) + radius * radius;
    if inside <= 0.0 { discard; }
    let near = -along - sqrt(inside);
    if near <= 0.0 { discard; }
    let normal = (start + ray * near) / radius;
    let edge = 1.0 - sqrt(inside) / radius;
    let swirl = textureSampleLevel(billows, repeated, normal * 0.35 + vec3(0.0, in.life.x * 2.0, in.life.y), 0.0).r;
    let soap = 0.5 + 0.5 * cos(6.2832 * (edge * 1.3 + swirl * 0.9 + vec3(0.0, 0.33, 0.67)));
    let light = mix(in.below, in.above, normal.y * 0.5 + 0.5) + in.sunlight * 0.5;
    let shine = pow(saturate(dot(reflect(ray, normal), sun.way)), 90.0);
    // It trembles before it pops.
    let left = 1.0 - smoothstep(0.85, 1.0, in.life.x) * (0.5 + 0.5 * sin(in.life.x * 700.0));
    let cover = (0.06 + 0.7 * edge * edge * edge) * left * smoothstep(radius, radius * 1.6, length(start));
    let color = shown(light * mix(vec3(0.95), soap, 0.55) + 0.12 * soap);
    return vec4(color * cover + shine * 0.7 * left, min(cover + shine * 0.5, 1.0));
}

/// On the screen, since the film would make a light this strong pale.
fn heat(paint: u32) -> vec3<f32> {
    if paint == SMALL { return vec3(0.02, 0.42, 1.0); }
    if paint == LARGE { return vec3(1.0, 0.2, 0.01); }
    return vec3(1.0, 0.75, 0.42);
}

fn spark(in: Particle) -> vec4<f32> {
    // Pointed behind, round ahead.
    let ahead = in.place.x * 0.5 + 0.5;
    let wide = mix(0.15, 1.0, ahead) * sqrt(saturate((1.0 - ahead) * 6.0));
    let core = saturate(1.0 - abs(in.place.y) / max(wide, 0.001));
    let glow = smoothstep(0.0, 0.5, core) * ahead * (1.0 - in.life.x * in.life.x);
    if glow < 0.01 { discard; }
    let color = mix(heat(in.paint), vec3(1.0), 0.8 * smoothstep(0.55, 1.0, core * ahead));
    return vec4(color * glow, glow * 0.6);
}

@if(!FLAT)
@fragment
fn fragment(in: Particle) -> @location(0) vec4<f32> {
    if in.paint == SMOKE { return puff(in); }
    if in.paint == BUBBLE { return bubble(in); }
    return spark(in);
}

/// Clouds cut out of paper and plain diamonds, which cost next to nothing.
@if(FLAT)
@fragment
fn fragment(in: Particle) -> @location(0) vec4<f32> {
    if in.paint == SMOKE {
        if dense(vec3(in.place, 0.0), in.life) < 0.12 { discard; }
        return vec4(0.45 * (1.0 - in.life.x));
    }
    if in.paint == BUBBLE {
        let edge = length(in.place) * 1.1;
        if edge > 1.0 { discard; }
        return select(vec4(0.1, 0.13, 0.15, 0.12), vec4(0.75, 0.92, 1.0, 1.0), edge > 0.93);
    }
    if abs(in.place.x) + abs(in.place.y) > 1.0 - in.life.x { discard; }
    return vec4(heat(in.paint), 1.0);
}
