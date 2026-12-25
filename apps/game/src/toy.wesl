import package::sun::Sun;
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
    var weights = array(4.0 - 3.0 * part, vec2(7.0), 1.0 + 3.0 * part);
    var offsets = array(
        (3.0 - 2.0 * part) / weights[0] - 2.0,
        (3.0 + part) / weights[1],
        part / weights[2] + 2.0,
    );
    let depth = saturate(at.z);
    var sum = 0.0;
    for (var y = 0; y < 3; y++) {
        for (var x = 0; x < 3; x++) {
            let place = (base - 0.5 + vec2(offsets[x].x, offsets[y].y)) / size;
            sum += weights[x].x * weights[y].y
                * textureSampleCompareLevel(map, closer, place, depth);
        }
    }
    return sum / 144.0;
}

fn sunlit(position: vec3<f32>, normal: vec3<f32>, to_sun: vec3<f32>) -> f32 {
    let raised = position + to_sun * DEPTH_OFFSET;
    let on_map = sun.scenery_from_world * vec4(raised + normal * sun.scenery_offset, 1.0);
    var light = lit(scenery_map, on_map.xyz);

    let seen = (sun.from_world * vec4(raised + normal * sun.kart_offset, 1.0)).xyz;
    let karts = arrayLength(&sun.karts);
    for (var kart = 0u; kart < karts; kart++) {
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
