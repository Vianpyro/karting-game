import package::sun::{CELLS, Sun};
import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{lights, view},
    pbr_lighting::{
        D_GGX, EnvBRDFApprox, F_AB, F_Schlick, V_SmithGGXCorrelated, fresnel,
        perceptualRoughnessToRoughness, specular_multiscatter,
    },
};
import bevy_render::maths::PI;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<storage, read> sun: Sun;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var scenery_map: texture_depth_2d;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var kart_map: texture_depth_2d;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var closer: sampler_comparison;

/// What Bevy gives a surface that is neither metallic nor told otherwise.
const F0: vec3<f32> = vec3(0.04);
const DEPTH_OFFSET: f32 = 0.02;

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

fn sunlit(position: vec3<f32>, normal: vec3<f32>, to_sun: vec3<f32>) -> f32 {
    let raised = position + to_sun * DEPTH_OFFSET;
    let on_map = sun.scenery_from_world * vec4(raised + normal * sun.scenery_offset, 1.0);
    var light = lit(scenery_map, on_map.xyz);

    let seen = (sun.from_world * vec4(raised + normal * sun.kart_offset, 1.0)).xyz;
    let karts = arrayLength(&sun.karts);
    let cell = min(vec2<u32>(saturate(on_map.xy) * f32(CELLS)), vec2(CELLS - 1u));
    let index = cell.y * CELLS + cell.x;
    for (var near = sun.cells[index / 4u][index % 4u]; near != 0u; near &= near - 1u) {
        let kart = countTrailingZeros(near);
        let at = (seen - sun.karts[kart][3].xyz) / sun.kart_reach;
        if all(abs(at.xy) < vec2(0.98)) && at.z < 1.0 {
            let across = (at.x * 0.5 + 0.5 + f32(kart)) / f32(karts);
            light *= lit(kart_map, vec3(across, 0.5 - at.y * 0.5, 0.5 - at.z * 0.5));
        }
    }
    return light;
}

/// The lighting of Bevy's standard material, for one sun and nothing else.
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let color = in.color.rgb;
    let perceptual_roughness = in.color.a;
    let roughness = perceptualRoughnessToRoughness(perceptual_roughness);
    let N = normalize(select(-in.world_normal, in.world_normal, front));
    let V = normalize(view.world_position - in.world_position.xyz);
    let L = lights.directional_lights[0].direction_to_light;
    let NdotV = max(dot(N, V), 0.0001);
    let NdotL = saturate(dot(N, L));
    let f_ab = F_AB(perceptual_roughness, NdotV);

    let ambient = EnvBRDFApprox(color, F_AB(1.0, NdotV))
        + EnvBRDFApprox(F0, f_ab) * saturate(dot(F0, vec3(50.0 * 0.33)));
    var light = ambient * lights.ambient_color.rgb;

    if NdotL > 0.0 {
        let H = normalize(L + V);
        let LdotH = saturate(dot(L, H));
        let f90 = 0.5 + 2.0 * roughness * LdotH * LdotH;
        let diffuse = color * F_Schlick(1.0, f90, NdotL) * F_Schlick(1.0, f90, NdotV) / PI;
        let specular = specular_multiscatter(
            D_GGX(roughness, saturate(dot(N, H))),
            V_SmithGGXCorrelated(roughness, NdotV, NdotL),
            fresnel(F0, LdotH),
            F0,
            f_ab,
            1.0,
        );
        light += (diffuse + specular) * NdotL * lights.directional_lights[0].color.rgb
            * sunlit(in.world_position.xyz, N, L);
    }
    return vec4(light * view.exposure, 1.0);
}
