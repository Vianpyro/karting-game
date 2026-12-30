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
const BUBBLE: u32 = 1;
const SPARK: u32 = 2;
const BOLT: u32 = 3;
const GLOW: u32 = 4;
const FLAME: u32 = 5;
const BLUE: u32 = 1;
const ORANGE: u32 = 2;

/// Of the ray through a puff.
const STEPS: u32 = 8;
/// The same through a flame.
const FLAME_STEPS: u32 = 12;
/// How much light a flame stops, for each metre.
const FIERCE: f32 = 16.0;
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
    @location(8) @interpolate(flat) heat: u32,
    /// From the mouth of a flame to its end, then a way across it.
    @location(9) @interpolate(flat) along: vec3<f32>,
    @location(10) @interpolate(flat) aside: vec3<f32>,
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
    out.heat = tag >> 19u;
    out.life = vec2(f32(tag & 255u), f32((tag >> 8u) & 255u)) / 255.0;
    out.place = corner;

    let middle = model[3].xyz;
    let to_eye = view.world_position - middle;
    let away = length(to_eye);
    let facing = to_eye / away;
    let radius = length(model[0].xyz);
    out.middle = vec4(middle, radius);
    if out.paint == SMOKE || out.paint == BUBBLE || out.paint == GLOW {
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
    } else if out.paint == FLAME {
        out.along = model[1].xyz;
        out.aside = model[0].xyz / radius;
        let half = out.along * 0.5;
        let whole = length(half) + radius;
        let from_half = to_eye - half;
        let far = length(from_half);
        let way = from_half / far;
        let right = normalize(cross(vec3(0.0, 1.0, 0.0), way));
        let up = cross(way, right);
        // Little in front, so that the kart hides what is behind it.
        let front = min(radius * 1.5, far * 0.4);
        out.world = middle + half + way * front
            + (right * corner.x + up * corner.y) * whole * (far - front) / far * 1.1;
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
fn hue(heat: u32) -> vec3<f32> {
    if heat == BLUE { return vec3(0.02, 0.5, 1.0); }
    if heat == ORANGE { return vec3(1.0, 0.36, 0.01); }
    return vec3(1.0, 0.75, 0.42);
}

/// The same colour, close to white.
fn hot(heat: u32) -> vec3<f32> { return pow(hue(heat), vec3(0.25)); }

/// Light adds to what is behind. `core` is the hottest part of it, white only at its brightest.
fn shining(in: Particle, light: f32, core: f32) -> vec4<f32> {
    if light + core < 0.01 { discard; }
    let hottest = mix(hot(in.heat), vec3(1.0), core * core);
    return vec4(hue(in.heat) * light + hottest * core, min(0.35 * light + 0.6 * core, 1.0));
}

/// A needle, pointed at both ends, that twinkles.
fn spark(in: Particle) -> vec4<f32> {
    let along = 1.0 - in.place.x * in.place.x;
    let core = saturate(1.0 - abs(in.place.y) / max(along * along, 0.001));
    let left = 1.0 - in.life.x * in.life.x;
    let twinkle = 0.7 + 0.3 * sin((in.life.x * 9.0 + in.life.y * 7.0) * 6.2832);
    let light = smoothstep(0.0, 0.6, core) * left * twinkle;
    return shining(in, light, 0.85 * light * smoothstep(0.35, 0.9, core));
}

/// From 0 to 1, the same for the same numbers.
fn drawn(n: f32, seed: f32) -> f32 {
    return fract(sin(n * 12.9898 + seed * 78.233) * 43758.547);
}

/// How far a point is from a broken line that leaves the wheel, across the square. The line jumps
/// to another shape half way through its life.
fn away_from_bolt(in: Particle) -> f32 {
    let at = in.place.x * 0.5 + 0.5;
    let corner = at * 7.0;
    let shape = in.life.y * 31.0 + floor(in.life.x * 2.0);
    let side = mix(drawn(floor(corner), shape), drawn(floor(corner) + 1.0, shape), fract(corner));
    return abs(in.place.y - (side - 0.5) * 1.3 * min(at * 5.0, 1.0));
}

fn bolt(in: Particle) -> vec4<f32> {
    let away = away_from_bolt(in);
    let at = in.place.x * 0.5 + 0.5;
    let left = sqrt(saturate(1.0 - at)) * (1.0 - in.life.x);
    let halo = pow(saturate(1.0 - away / 0.6), 3.0);
    let line = smoothstep(0.16, 0.04, away);
    return shining(in, (0.7 * halo + line) * left, line * left);
}

/// How far the light reaches in this direction, from 0 to 1. Each glow has its own rays.
fn reach(in: Particle) -> f32 {
    let way = in.place / max(length(in.place), 0.001);
    let rays = textureSampleLevel(billows, repeated, vec3(way * 0.8, in.life.y * 7.0), 0.0).r;
    return 0.3 + 0.7 * smoothstep(0.35, 0.75, rays);
}

fn glow(in: Particle) -> vec4<f32> {
    let away = length(in.place);
    if away >= 1.0 { discard; }
    let left = 1.0 - in.life.x;
    let soft = pow(1.0 - away, 2.5);
    let rays = pow(saturate(1.0 - away / reach(in)), 1.6);
    let core = smoothstep(0.3, 0.0, away);
    return shining(in, (0.5 * soft + 0.8 * rays) * left, 0.8 * core * left);
}

/// How deep a place is in a flame, below 0 outside, then how far from its mouth, from 0 to 1. Its
/// noise goes away from the kart and tears its end.
fn inside_flame(in: Particle, from_mouth: vec3<f32>) -> vec2<f32> {
    let long = length(in.along);
    let way = in.along / long;
    let out = dot(from_mouth, way);
    let far = out / long;
    if far <= 0.0 || far >= 1.0 { return vec2(-1.0, 0.0); }
    let across = vec2(dot(from_mouth, in.aside), dot(from_mouth, cross(way, in.aside)));
    let apart = vec3(in.life.y * 3.0, in.life.y * 5.0, 0.0);
    // The small tongues go twice as fast as the large ones.
    let large = textureSampleLevel(billows, repeated, vec3(across * 1.4, out * 0.7 - in.life.x) + apart, 0.0).r;
    let small = textureSampleLevel(billows, repeated, vec3(across * 3.4, out * 1.5 - in.life.x * 2.0) + apart, 0.0).r;
    let torn = 1.0 - (0.6 * large + 0.4 * small);
    let wide = mix(0.55, 1.0, smoothstep(0.0, 0.25, far)) * pow(1.0 - far, 0.4);
    return vec2(wide - length(across) / in.middle.w - torn * mix(0.2, 1.5, far), far);
}

/// Where the ray enters what surrounds a flame, and how long it stays there.
fn through_flame(in: Particle, start: vec3<f32>, ray: vec3<f32>) -> vec2<f32> {
    let long = length(in.along);
    let way = in.along / long;
    let wide = in.middle.w;
    // A tube around it, then a ball for a ray that follows the tube.
    let turn = ray - way * dot(ray, way);
    let away = start - way * dot(start, way);
    let a = max(dot(turn, turn), 0.0001);
    let b = dot(away, turn);
    let tube = b * b - a * (dot(away, away) - wide * wide);
    let from_half = start - in.along * 0.5;
    let half = long * 0.5 + wide;
    let along = dot(from_half, ray);
    let ball = along * along - dot(from_half, from_half) + half * half;
    if tube <= 0.0 || ball <= 0.0 { return vec2(0.0); }
    let near = max(max((-b - sqrt(tube)) / a, -along - sqrt(ball)), 0.0);
    return vec2(near, min((-b + sqrt(tube)) / a, -along + sqrt(ball)) - near);
}

/// The light in the air around a flame, from 0 to 1.
fn around_flame(in: Particle, start: vec3<f32>, ray: vec3<f32>) -> f32 {
    let half = in.along * 0.5;
    let from_half = start - half;
    // The closest place of the ray to the line of the flame.
    let across = half - ray * dot(half, ray);
    let away = from_half - ray * dot(from_half, ray);
    let place = clamp(dot(away, across) / max(dot(across, across), 0.0001), -1.0, 1.0);
    let far = length(away - across * place) / (length(half) + in.middle.w);
    return pow(saturate(1.0 - far), 3.0);
}

/// From the red of the edge to the pale yellow of the heart, blue where the gas comes out.
fn fire(deep: f32, far: f32) -> vec3<f32> {
    let hot = saturate(deep * 1.5 + 0.2 * (1.0 - far));
    let edge = mix(vec3(0.9, 0.05, 0.0), vec3(1.0, 0.3, 0.0), smoothstep(0.05, 0.4, hot));
    let heart = mix(edge, vec3(1.0, 0.85, 0.3), smoothstep(0.4, 0.8, hot));
    return mix(heart, vec3(0.15, 0.4, 1.0), 0.75 * smoothstep(0.2, 0.0, far));
}

fn flame(in: Particle) -> vec4<f32> {
    let eye = view.world_position;
    let ray = normalize(in.world - eye);
    let start = eye - in.middle.xyz;
    let halo = 0.2 * around_flame(in, start, ray);
    let crossed = through_flame(in, start, ray);
    let step = crossed.y / f32(FLAME_STEPS);
    let grain = fract(52.9829189 * fract(dot(in.position.xy, vec2(0.06711056, 0.00583715))));
    var deepest = vec2(0.0);
    var through = 1.0;
    for (var n = 0u; n < FLAME_STEPS; n++) {
        let here = inside_flame(in, start + ray * (crossed.x + step * (f32(n) + grain)));
        if here.x <= 0.0 { continue; }
        let taken = 1.0 - exp(-smoothstep(0.0, 0.25, here.x) * FIERCE * step);
        if here.x > deepest.x { deepest = here; }
        through *= 1.0 - taken;
    }
    let cover = 1.0 - through;
    if cover + halo < 0.004 { discard; }
    // Lets through some of what is behind, since it shines more than it hides.
    return vec4(fire(deepest.x, deepest.y) * cover + vec3(1.0, 0.25, 0.01) * halo * through, cover * 0.8);
}

@if(!FLAT)
@fragment
fn fragment(in: Particle) -> @location(0) vec4<f32> {
    if in.paint == SMOKE { return puff(in); }
    if in.paint == BUBBLE { return bubble(in); }
    if in.paint == BOLT { return bolt(in); }
    if in.paint == GLOW { return glow(in); }
    if in.paint == FLAME { return flame(in); }
    return spark(in);
}

/// Clouds cut out of paper, plain diamonds and broken lines, which cost next to nothing.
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
    if in.paint == BOLT {
        if away_from_bolt(in) > 0.2 * (1.0 - in.life.x) { discard; }
        return vec4(hot(in.heat), 1.0);
    }
    if in.paint == GLOW {
        let away = length(in.place) / (reach(in) * (1.0 - 0.5 * in.life.x));
        if away > 0.8 { discard; }
        return vec4(mix(vec3(1.0), hue(in.heat), smoothstep(0.3, 0.35, away)), 1.0);
    }
    if in.paint == FLAME {
        let eye = view.world_position;
        let ray = normalize(in.world - eye);
        let start = eye - in.middle.xyz;
        let crossed = through_flame(in, start, ray);
        var deep = 0.0;
        for (var n = 0u; n < STEPS; n++) {
            let at = crossed.x + crossed.y * (f32(n) + 0.5) / f32(STEPS);
            deep = max(deep, inside_flame(in, start + ray * at).x);
        }
        if deep <= 0.0 { discard; }
        return vec4(select(vec3(1.0, 0.36, 0.01), vec3(1.0, 0.85, 0.3), deep > 0.35), 1.0);
    }
    if abs(in.place.x) + abs(in.place.y) > 1.0 - in.life.x { discard; }
    return vec4(hue(in.heat), 1.0);
}
