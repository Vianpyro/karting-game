import package::sun::{CELLS, GRID_PLACES, Sun};
import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
    pbr_lighting::{
        D_GGX, EnvBRDFApprox, F_AB, V_SmithGGXCorrelated, fresnel,
        perceptualRoughnessToRoughness, specular_multiscatter,
    },
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sun: Sun;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var scenery_map: texture_depth_2d;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var kart_map: texture_depth_2d;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var closer: sampler_comparison;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var grains: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var repeated: sampler;

const DEPTH_OFFSET: f32 = 0.02;

/// Numbers of the materials, as in matter.rs.
const FELT: u32 = 1;
const METAL: u32 = 8;
const BULB: u32 = 12;

/// How far the headlights reach, and how much they widen for each metre. As in sunlight.rs.
const BEAM_REACH: f32 = 18.0;
const BEAM_START: f32 = 0.25;
const BEAM_SPREAD: f32 = 0.5;

/// How much light a kart that glows adds to its colours.
const GLOW: f32 = 0.35;

/// From the middle of a kart to a camera that does not see it any more, and to one that sees it
/// whole. As in sunlight.rs.
const UNSEEN: f32 = 0.9;
const WHOLE: f32 = 3.5;

/// Karts are at -1 and below. At the edge of a triangle, the light of a lamp falls a little below zero.
const NO_KART: f32 = -0.5;

/// Leaves out some pixels of a kart that others pass through, and more and more of one that comes
/// close to the camera, evenly spread by the matrix of Bayer.
@if(SIEVE)
fn sift(at: vec4<f32>, lamps: f32) {
    let kart = sun.karts[u32(-lamps - 0.5)][3];
    let eye = (sun.from_world * vec4(view.world_position, 1.0)).xyz;
    let cover = kart.w * smoothstep(UNSEEN, WHOLE, distance(eye, kart.xyz));
    let pixel = vec2<u32>(at.xy);
    let mixed = pixel.x ^ pixel.y;
    let rank = ((mixed & 1u) << 3u) | ((pixel.y & 1u) << 2u) | (mixed & 2u) | ((pixel.y & 2u) >> 1u);
    if cover * 16.0 < f32(rank) + 0.5 {
        discard;
    }
}
@if(!SIEVE)
fn sift(at: vec4<f32>, lamps: f32) {}

/// How much a part of a kart glows. The rest of the world has no number.
fn glow(lamps: f32) -> f32 {
    if lamps < NO_KART {
        return sun.karts[u32(-lamps - 0.5)][2].w;
    }
    return 0.0;
}

/// The filter of Bevy: https://web.archive.org/web/20230210095515/http://the-witness.net/news/2013/09/shadow-mapping-summary-part-1
fn lit(map: texture_depth_2d, at: vec3<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(map));
    let texel = at.xy * size;
    let base = floor(texel + 0.5);
    let part = texel + 0.5 - base;
    let depth = saturate(at.z);
    // Weights and places of the first, middle and last taps, across and down.
    let w0 = 4.0 - 3.0 * part;
    let w2 = 1.0 + 3.0 * part;
    let start = base - 0.5;
    let p0 = (start + (3.0 - 2.0 * part) / w0 - 2.0) / size;
    let p1 = (start + (3.0 + part) / 7.0) / size;
    let p2 = (start + part / w2 + 2.0) / size;

    // They agree everywhere but at the edge of a shadow.
    let corners = vec4(
        textureSampleCompareLevel(map, closer, p0, depth),
        textureSampleCompareLevel(map, closer, vec2(p2.x, p0.y), depth),
        textureSampleCompareLevel(map, closer, vec2(p0.x, p2.y), depth),
        textureSampleCompareLevel(map, closer, p2, depth),
    );
    let agreed = dot(corners, vec4(0.25));
    if agreed == 0.0 || agreed == 1.0 {
        return agreed;
    }
    let sides = vec4(
        textureSampleCompareLevel(map, closer, vec2(p1.x, p0.y), depth),
        textureSampleCompareLevel(map, closer, vec2(p0.x, p1.y), depth),
        textureSampleCompareLevel(map, closer, vec2(p2.x, p1.y), depth),
        textureSampleCompareLevel(map, closer, vec2(p1.x, p2.y), depth),
    );
    let middle = textureSampleCompareLevel(map, closer, p1, depth);
    let sum = dot(corners, vec4(w0.x * w0.y, w2.x * w0.y, w0.x * w2.y, w2.x * w2.y))
        + 7.0 * dot(sides, vec4(w0.y, w0.x, w2.x, w2.y))
        + 49.0 * middle;
    return sum / 144.0;
}

/// The bits of the cell where a point is on the map of the scenery.
fn neighbours(on_map: vec2<f32>) -> u32 {
    let cell = min(vec2<u32>(saturate(on_map) * f32(CELLS)), vec2(CELLS - 1u));
    let index = cell.y * CELLS + cell.x;
    return sun.cells[index / 4u][index % 4u];
}

/// Where a point is for the lights that move.
struct Spot {
    raised: vec3<f32>,
    on_map: vec3<f32>,
    neighbours: u32,
}

fn spot(position: vec3<f32>, normal: vec3<f32>) -> Spot {
    let raised = position + sun.way * DEPTH_OFFSET;
    let on_map = sun.scenery_from_world * vec4(raised + normal * sun.scenery_offset, 1.0);
    return Spot(raised, on_map.xyz, neighbours(on_map.xy));
}

fn sunlit(spot: Spot, normal: vec3<f32>) -> f32 {
    var light = lit(scenery_map, spot.on_map);
    if light == 0.0 {
        return 0.0;
    }

    let seen = (sun.from_world * vec4(spot.raised + normal * sun.kart_offset, 1.0)).xyz;
    let karts = sun.count;
    let shaded = spot.neighbours & ((1u << GRID_PLACES) - 1u);
    for (var near = shaded; near != 0u; near &= near - 1u) {
        let kart = countTrailingZeros(near);
        let at = (seen - sun.karts[kart][3].xyz) / sun.kart_reach;
        if all(abs(at.xy) < vec2(0.98)) && at.z < 1.0 {
            let across = (at.x * 0.5 + 0.5 + f32(kart)) / karts;
            light *= lit(kart_map, vec3(across, 0.5 - at.y * 0.5, 0.5 - at.z * 0.5));
        }
    }
    return light;
}

@if(!NIGHT)
fn headlights(position: vec3<f32>, normal: vec3<f32>, matter: u32, neighbours: u32) -> f32 {
    return 0.0;
}

/// Without shadows. The body of a kart is behind its own lamps.
@if(NIGHT)
fn headlights(position: vec3<f32>, normal: vec3<f32>, matter: u32, neighbours: u32) -> f32 {
    if sun.headlights == 0.0 || (sun.headlights == 1.0 && matter != FELT) {
        return 0.0;
    }
    let at = vec4(position, 1.0);
    var light = 0.0;
    for (var near = neighbours >> GRID_PLACES; near != 0u; near &= near - 1u) {
        let kart = countTrailingZeros(near);
        let along = dot(sun.beam_from_world[kart][2], at);
        if along <= 0.0 || along >= BEAM_REACH {
            continue;
        }
        let aside = vec2(dot(sun.beam_from_world[kart][0], at), dot(sun.beam_from_world[kart][1], at));
        let wide = BEAM_START + BEAM_SPREAD * along;
        let inside = 1.0 - dot(aside, aside) / (wide * wide);
        if inside <= 0.0 {
            continue;
        }
        let away = 1.0 - along / BEAM_REACH;
        let to_lamp = normalize(sun.beam_from_world[kart][3].xyz - position);
        // Rough ground answers light that grazes it more than its slope alone would.
        let facing_it = saturate(dot(normal, to_lamp) * 0.75 + 0.25);
        light += inside * inside * away * away * facing_it / (1.0 + 0.03 * along * along);
    }
    return light;
}

/// AgX with some contrast, after https://iolite-engine.com/blog_posts/minimal_agx_implementation
fn shown(light: vec3<f32>) -> vec3<f32> {
    let into = mat3x3(
        0.842479062253094, 0.0423282422610123, 0.0423756549057051,
        0.0784335999999992, 0.878468636469772, 0.0784336,
        0.0792237451477643, 0.0791661274605434, 0.879142973793104,
    );
    let out = mat3x3(
        1.19687900512017, -0.0528968517574562, -0.0529716355144438,
        -0.0980208811401368, 1.15190312990417, -0.0980434501171241,
        -0.0990297440797205, -0.0989611768448433, 1.15107367264116,
    );
    let x = saturate((log2(max(into * light, vec3(1e-10))) + 12.47393) / 16.5);
    // Within a fifth of a level of the screen from the curve of that page to the power 1.25:
    // 15.5 x^6 - 40.14 x^5 + 31.96 x^4 - 6.868 x^3 + 0.4298 x^2 + 0.1191 x - 0.00232
    let firm = x * x * (0.8002048 + x * (-5.746086 + x * (14.44956
        + x * (4.841144 + x * (-27.78261 + x * 14.43669)))));
    let grey = dot(firm, vec3(0.2126, 0.7152, 0.0722));
    let vivid = out * (grey + (firm - grey) * 1.12);
    // The power 2.2, within a third of a level.
    let v = saturate(vivid);
    return v * v * (0.5284552 + v * (1.15628 + v * (-1.173566 + v * 0.4913879)));
}

@if(DEPTH)
@fragment
fn fragment() {}

/// Plain colours: the light of the sky, then that of the sun.
@if(FLAT)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    sift(in.position, in.uv_b.y);
    let color = in.color.rgb;
    if u32(round(in.color.a)) == BULB {
        return vec4(color, 1.0);
    }
    let N = normalize(select(-in.world_normal, in.world_normal, front));
    var light = mix(sun.ground.rgb, sun.sky.rgb, N.y * 0.5 + 0.5);
    let facing = dot(N, sun.way);
    if facing > 0.0 {
        light += sun.color.rgb * facing * sunlit(spot(in.world_position.xyz, N), N);
    }
    return vec4(mix(color * light, vec3(1.0), GLOW * glow(in.uv_b.y)), 1.0);
}

@if(!FLAT && !DEPTH)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    sift(in.position, in.uv_b.y);
    // Without the rounding, NVIDIA cards read the layer from the sum before it is cut.
    let matter = u32(round(in.color.a));
    let grain = textureSample(grains, repeated, in.uv, matter);
    let position = in.world_position.xyz;
    let across = dpdx(position);
    let down = dpdy(position);
    let uv_across = dpdx(in.uv);
    let uv_down = dpdy(in.uv);
    if matter == BULB {
        return vec4(shown(in.color.rgb), 1.0);
    }

    // The slopes of the grain turn the normal, after http://www.thetenthplanet.de/archives/1180
    let flat_normal = normalize(select(-in.world_normal, in.world_normal, front));
    let right = cross(down, flat_normal);
    let up = cross(flat_normal, across);
    let T = right * uv_across.x + up * uv_down.x;
    let B = right * uv_across.y + up * uv_down.y;
    let slope = grain.xy * 2.0 - 1.0;
    let size = inverseSqrt(max(max(dot(T, T), dot(B, B)), 1e-20));
    let N = normalize(flat_normal - (T * slope.x + B * slope.y) * size);

    let color = in.color.rgb * grain.a * 2.0;
    let is_metal = matter == METAL;
    let base = select(color, vec3(0.0), is_metal);
    let F0 = select(vec3(0.04), color, is_metal);

    var open = in.uv_b.x;
    var lamps = in.uv_b.y;
    let glows = GLOW * glow(lamps);
    // A kart moves, and carries its number instead.
    if lamps < NO_KART {
        let kart = sun.karts[u32(-lamps - 0.5)];
        open *= kart[0].w;
        lamps = kart[1].w;
    }
    lamps = max(lamps, 0.0);

    let here = spot(position, flat_normal);
    let V = normalize(view.world_position - position);
    let NdotV = max(dot(N, V), 0.0001);
    let perceptual_roughness = grain.b;
    let f_ab = F_AB(perceptual_roughness, NdotV);
    let R = reflect(-V, N);
    let blur = 0.08 + perceptual_roughness;
    let around = mix(sun.ground.rgb, sun.sky.rgb, N.y * 0.5 + 0.5);
    let mirrored = mix(sun.ground.rgb, sun.sky.rgb, smoothstep(-blur, blur, R.y))
        + sun.lamps.rgb * lamps * 0.5;
    var light = base * (around * open + sun.lamps.rgb * lamps)
        + mirrored * EnvBRDFApprox(F0, f_ab) * mix(open, 1.0, 0.2);
    if matter == FELT {
        // Its fibres catch the light that comes from behind.
        let edge = 1.0 - NdotV;
        light += around * open * edge * edge * edge * 0.3;
    }
    light += (base + F0) * sun.beams.rgb * headlights(position, N, matter, here.neighbours);

    let L = sun.way;
    let NdotL = dot(N, L);
    var sunlight = 0.0;
    if NdotL > 0.0 {
        sunlight = sunlit(here, flat_normal);
    }
    if sunlight > 0.0 {
        let H = normalize(L + V);
        let roughness = perceptualRoughnessToRoughness(perceptual_roughness);
        let specular = specular_multiscatter(
            D_GGX(roughness, saturate(dot(N, H))),
            V_SmithGGXCorrelated(roughness, NdotV, NdotL),
            fresnel(F0, saturate(dot(L, H))),
            F0,
            f_ab,
            1.0,
        );
        // The colour of the sun already has the pi of the diffuse light.
        light += (base + specular * 3.1416) * NdotL * sun.color.rgb * sunlight;
    }
    return vec4(mix(shown(light), vec3(1.0), glows), 1.0);
}
