import package::sun::{GRID_PLACES, Sun};
import bevy_pbr::deferred::types::unpack_24bit_normal;
import bevy_render::utils::octahedral_decode;
import bevy_render::view::View;
import bevy_solari::scene::bindings::trace_ray;

enable wgpu_ray_query;

@group(1) @binding(0) var<uniform> view: View;
@group(1) @binding(1) var<uniform> sun: Sun;
@group(1) @binding(2) var surfaces: texture_2d<u32>;
@group(1) @binding(3) var depths: texture_depth_2d;
@group(1) @binding(4) var light: texture_2d<f32>;
@group(1) @binding(5) var out: texture_storage_2d<rgba16float, write>;

/// As in sunlight.rs and toy.wesl.
const REACH: f32 = 18.0;
const START: f32 = 0.25;
const SPREAD: f32 = 0.5;
/// Between the two lamps of a kart and its middle.
const APART: f32 = 0.3;
/// Around a lamp, what belongs to it lets its light through.
const LAMP: f32 = 0.45;

/// What the headlights of one kart give to a point, without shadows.
fn beam(from_world: mat4x4<f32>, position: vec3<f32>, normal: vec3<f32>) -> f32 {
    let at = vec4(position, 1.0);
    let along = dot(from_world[2], at);
    if along <= 0.0 || along >= REACH { return 0.0; }
    let aside = vec2(dot(from_world[0], at), dot(from_world[1], at));
    let wide = START + SPREAD * along;
    let inside = 1.0 - dot(aside, aside) / (wide * wide);
    if inside <= 0.0 { return 0.0; }
    let away = 1.0 - along / REACH;
    let facing = saturate(dot(normal, normalize(from_world[3].xyz - position)) * 0.75 + 0.25);
    return inside * inside * away * away * facing / (1.0 + 0.03 * along * along);
}

fn is_seen(position: vec3<f32>, normal: vec3<f32>, lamp: vec3<f32>) -> f32 {
    let start = position + normal * 0.02;
    let to = lamp - start;
    let away = length(to);
    if away <= LAMP { return 1.0; }
    let hit = trace_ray(start, to / away, 0.01, away - LAMP, RAY_FLAG_TERMINATE_ON_FIRST_HIT);
    return select(0.0, 1.0, hit.kind == RAY_QUERY_INTERSECTION_NONE);
}

/// Adds the headlights to the light that is already smooth.
@compute @workgroup_size(8, 8)
fn beams(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = vec2<i32>(id.xy);
    let size = vec2<i32>(textureDimensions(surfaces));
    if any(at >= size) { return; }
    var lit = textureLoad(light, at, 0);
    let depth = textureLoad(depths, at, 0);
    if sun.headlights > 0.0 && depth > 0.0 {
        let uv = (vec2<f32>(at) + 0.5) / vec2<f32>(size);
        let place = view.world_from_clip * vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
        let position = place.xyz / place.w;
        let normal = octahedral_decode(unpack_24bit_normal(textureLoad(surfaces, at, 0).a));
        for (var kart = 0u; kart < GRID_PLACES; kart++) {
            let from_world = sun.beam_from_world[kart];
            let strength = beam(from_world, position, normal);
            if strength < 0.002 { continue; }
            let lamp = from_world[3].xyz;
            let aside = from_world[0].xyz * APART;
            let seen = is_seen(position, normal, lamp - aside) + is_seen(position, normal, lamp + aside);
            lit = vec4(lit.rgb + sun.beams.rgb * strength * seen * 0.5, lit.a);
        }
    }
    textureStore(out, at, lit);
}
