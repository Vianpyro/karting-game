import bevy_pbr::deferred::types::unpack_24bit_normal;
import bevy_pbr::render::rgb9e5::rgb9e5_to_vec3_;
import bevy_render::utils::octahedral_decode;
import bevy_render::view::View;

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var surfaces: texture_2d<u32>;
@group(0) @binding(2) var depths: texture_depth_2d;
@group(0) @binding(3) var motions: texture_2d<f32>;
/// The picture with its grain.
@group(0) @binding(4) var raw: texture_2d<f32>;
/// Light in the first three, and what each pass says in the last.
@group(0) @binding(5) var light: texture_2d<f32>;
/// The normal, the distance, and the mean of the squares of the light.
@group(0) @binding(6) var places: texture_2d<f32>;
@group(0) @binding(7) var last: texture_2d<f32>;
@group(0) @binding(8) var smoothly: sampler;
@group(0) @binding(9) var out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(10) var out_too: texture_storage_2d<rgba16float, write>;

/// Pictures that are remembered at most.
const LONGEST: f32 = 48.0;
/// Light brighter than this is a grain more than a lamp.
const DAZZLING: f32 = 40.0;
/// The brightest that a lamp looks.
const GLARE: f32 = 3.0;
const WEIGHTS = array<f32, 3>(0.375, 0.25, 0.0625);

fn size() -> vec2<i32> { return vec2<i32>(textureDimensions(surfaces)); }

fn brightness(color: vec3<f32>) -> f32 { return dot(color, vec3(0.2126, 0.7152, 0.0722)); }

fn away(at: vec2<i32>) -> f32 {
    let depth = textureLoad(depths, at, 0);
    return select(view.clip_from_view[3][2] / depth, 0.0, depth == 0.0);
}

fn normal(at: vec2<i32>) -> vec3<f32> {
    return octahedral_decode(unpack_24bit_normal(textureLoad(surfaces, at, 0).a));
}

fn paint(at: vec2<i32>) -> vec3<f32> {
    let base = unpack4x8unorm(textureLoad(surfaces, at, 0).r).rgb;
    return max(pow(base, vec3(2.2)), vec3(0.02));
}

fn shine(at: vec2<i32>) -> vec3<f32> { return rgb9e5_to_vec3_(textureLoad(surfaces, at, 0).g); }

fn packed(normal: vec3<f32>) -> vec2<f32> {
    let flat = normal.xy / (abs(normal.x) + abs(normal.y) + abs(normal.z));
    let folded = (1.0 - abs(flat.yx)) * select(vec2(-1.0), vec2(1.0), flat >= vec2(0.0));
    return select(folded, flat, normal.z >= 0.0);
}

fn unpacked(flat: vec2<f32>) -> vec3<f32> {
    var way = vec3(flat, 1.0 - abs(flat.x) - abs(flat.y));
    let under = saturate(-way.z);
    way = vec3(way.xy + select(vec2(under), vec2(-under), way.xy >= vec2(0.0)), way.z);
    return normalize(way);
}

/// The light that a surface got in this picture, without its colour.
fn arrived(at: vec2<i32>) -> vec3<f32> {
    if any(shine(at) > vec3(0.0)) { return vec3(0.0); }
    let got = max(textureLoad(raw, at, 0).rgb, vec3(0.0)) / paint(at);
    return got * min(1.0, DAZZLING / max(brightness(got), 1e-4));
}

/// Adds the new light to what is remembered of the same place.
@compute @workgroup_size(8, 8)
fn remember(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = vec2<i32>(id.xy);
    if any(at >= size()) { return; }
    let z = away(at);
    if z == 0.0 {
        textureStore(out, at, vec4(0.0));
        textureStore(out_too, at, vec4(0.0));
        return;
    }
    let N = normal(at);
    let new_light = arrived(at);
    let square = brightness(new_light) * brightness(new_light);

    let motion = textureLoad(motions, at, 0).rg * vec2<f32>(size());
    let was = vec2<f32>(at) - motion;
    let corner = floor(was);
    let part = was - corner;
    var known = vec4(0.0);
    var known_square = 0.0;
    var total = 0.0;
    for (var n = 0; n < 4; n++) {
        let step = vec2(n & 1, n >> 1u);
        let source = vec2<i32>(corner) + step;
        if any(source < vec2(0)) || any(source >= size()) { continue; }
        let place = textureLoad(places, source, 0);
        if place.z == 0.0 || abs(place.z - z) > 0.3 + 0.04 * z { continue; }
        if dot(unpacked(place.xy), N) < 0.85 { continue; }
        let share = mix(1.0 - part, part, vec2<f32>(step));
        let weight = share.x * share.y;
        known += weight * textureLoad(light, source, 0);
        known_square += weight * place.w;
        total += weight;
    }
    var length = 1.0;
    if total > 0.01 {
        known /= total;
        length = min(known.a + 1.0, LONGEST);
        // A shadow that moves leaves a trail unless the memory stays near what is seen around.
        var mean = vec3(0.0);
        var squares = vec3(0.0);
        var count = 0.0;
        for (var y = -3; y <= 3; y++) {
            for (var x = -3; x <= 3; x++) {
                let near = at + vec2(x, y);
                if any(near < vec2(0)) || any(near >= size()) || dot(normal(near), N) < 0.85 { continue; }
                let seen = arrived(near);
                mean += seen;
                squares += seen * seen;
                count += 1.0;
            }
        }
        mean /= count;
        let spread = sqrt(max(squares / count - mean * mean, vec3(0.0)));
        let kept = clamp(known.rgb, mean - spread, mean + spread);
        let moved = abs(brightness(kept) - brightness(known.rgb)) / max(brightness(known.rgb), 0.01);
        length = max(1.0, length * (1.0 - saturate(moved)));
        known = vec4(kept, known.a);
    }
    let fresh = 1.0 / length;
    textureStore(out, at, vec4(mix(known.rgb, new_light, fresh), length));
    textureStore(out_too, at, vec4(packed(N), z, mix(known_square / max(total, 0.01), square, fresh)));
}

/// How much the light of a place still changes by chance.
fn doubt(at: vec2<i32>, first: bool) -> f32 {
    let here = textureLoad(light, at, 0);
    if !first { return here.a; }
    let mean = brightness(here.rgb);
    let spread = max(textureLoad(places, at, 0).w - mean * mean, 0.0);
    // Too few pictures say nothing sure.
    return max(spread, 0.5 * mean * mean * step(here.a, 4.0)) / max(here.a, 1.0);
}

/// Mixes the light of neighbours on the same surface, further apart in each turn.
/// After https://cg.ivd.kit.edu/publications/2017/svgf/svgf_preprint.pdf
fn smooth_out(id: vec2<u32>, reach: i32, first: bool) {
    let at = vec2<i32>(id);
    if any(at >= size()) { return; }
    let place = textureLoad(places, at, 0);
    if place.z == 0.0 {
        textureStore(out, at, vec4(0.0));
        return;
    }
    let N = unpacked(place.xy);
    let here = textureLoad(light, at, 0).rgb;
    let bright = brightness(here);
    // The doubt itself is uncertain, so that of the neighbours counts too.
    var around = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let near = clamp(at + vec2(x, y), vec2(0), size() - 1);
            around += doubt(near, first) * select(0.125, 0.25, x == 0) * select(0.5, 1.0, y == 0);
        }
    }
    let tolerance = 4.0 * sqrt(max(around, 0.0)) + 0.01 + 0.02 * bright;
    // How fast the distance changes along the surface.
    let right = textureLoad(places, clamp(at + vec2(1, 0), vec2(0), size() - 1), 0).z - place.z;
    let left = place.z - textureLoad(places, clamp(at - vec2(1, 0), vec2(0), size() - 1), 0).z;
    let down = textureLoad(places, clamp(at + vec2(0, 1), vec2(0), size() - 1), 0).z - place.z;
    let up = place.z - textureLoad(places, clamp(at - vec2(0, 1), vec2(0), size() - 1), 0).z;
    let slope = vec2(
        select(left, right, abs(right) < abs(left)),
        select(up, down, abs(down) < abs(up)),
    );

    var sum = here * 0.140625;
    var sum_doubt = doubt(at, first) * 0.140625 * 0.140625;
    var total = 0.140625;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            if x == 0 && y == 0 { continue; }
            let step = vec2(x, y) * reach;
            let source = at + step;
            if any(source < vec2(0)) || any(source >= size()) { continue; }
            let other = textureLoad(places, source, 0);
            if other.z == 0.0 { continue; }
            let there = textureLoad(light, source, 0).rgb;
            let expected = dot(slope, vec2<f32>(step));
            let far = abs(other.z - place.z - expected) / (0.02 * place.z + 0.5 * abs(expected) + 0.01);
            let turned = pow(saturate(dot(N, unpacked(other.xy))), 64.0);
            let differs = abs(brightness(there) - bright) / tolerance;
            let weight = WEIGHTS[abs(x)] * WEIGHTS[abs(y)] * turned * exp(-far - differs);
            sum += weight * there;
            sum_doubt += weight * weight * doubt(source, first);
            total += weight;
        }
    }
    textureStore(out, at, vec4(sum / total, sum_doubt / (total * total)));
}

@compute @workgroup_size(8, 8)
fn smooth_1(@builtin(global_invocation_id) id: vec3<u32>) { smooth_out(id.xy, 1, true); }
@compute @workgroup_size(8, 8)
fn smooth_2(@builtin(global_invocation_id) id: vec3<u32>) { smooth_out(id.xy, 2, false); }
@compute @workgroup_size(8, 8)
fn smooth_4(@builtin(global_invocation_id) id: vec3<u32>) { smooth_out(id.xy, 4, false); }
@compute @workgroup_size(8, 8)
fn smooth_8(@builtin(global_invocation_id) id: vec3<u32>) { smooth_out(id.xy, 8, false); }
@compute @workgroup_size(8, 8)
fn smooth_16(@builtin(global_invocation_id) id: vec3<u32>) { smooth_out(id.xy, 16, false); }

/// AgX with some contrast, as in toy.wesl.
fn shown(light: vec3<f32>) -> vec3<f32> {
    let into = mat3x3(
        0.842479062253094, 0.0423282422610123, 0.0423756549057051,
        0.0784335999999992, 0.878468636469772, 0.0784336,
        0.0792237451477643, 0.0791661274605434, 0.879142973793104,
    );
    let source = mat3x3(
        1.19687900512017, -0.0528968517574562, -0.0529716355144438,
        -0.0980208811401368, 1.15190312990417, -0.0980434501171241,
        -0.0990297440797205, -0.0989611768448433, 1.15107367264116,
    );
    let x = saturate((log2(max(into * light, vec3(1e-10))) + 12.47393) / 16.5);
    let firm = x * x * (0.8002048 + x * (-5.746086 + x * (14.44956
        + x * (4.841144 + x * (-27.78261 + x * 14.43669)))));
    let grey = dot(firm, vec3(0.2126, 0.7152, 0.0722));
    let vivid = source * (grey + (firm - grey) * 1.12);
    let v = saturate(vivid);
    return v * v * (0.5284552 + v * (1.15628 + v * (-1.173566 + v * 0.4913879)));
}

fn color(at: vec2<i32>) -> vec3<f32> {
    if textureLoad(depths, at, 0) == 0.0 {
        return textureLoad(raw, at, 0).rgb;
    }
    let shining = shine(at);
    if any(shining > vec3(0.0)) {
        // A lamp lights more than the picture can show.
        return shown(shining * min(1.0, GLARE / brightness(shining)));
    }
    return shown(textureLoad(light, at, 0).rgb * paint(at));
}

/// Puts the colours back, then mixes the last pictures, each drawn from a slightly different place.
@compute @workgroup_size(8, 8)
fn compose(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = vec2<i32>(id.xy);
    if any(at >= size()) { return; }
    let here = color(at);
    var mean = vec3(0.0);
    var squares = vec3(0.0);
    var closest = at;
    var nearest = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let near = clamp(at + vec2(x, y), vec2(0), size() - 1);
            let seen = color(near);
            mean += seen / 9.0;
            squares += seen * seen / 9.0;
            let depth = textureLoad(depths, near, 0);
            if depth > nearest {
                nearest = depth;
                closest = near;
            }
        }
    }
    let spread = 1.25 * sqrt(max(squares - mean * mean, vec3(0.0)));
    let was = (vec2<f32>(at) + 0.5) / vec2<f32>(size()) - textureLoad(motions, closest, 0).rg;
    var picture = here;
    if all(was == saturate(was)) {
        let known = textureSampleLevel(last, smoothly, was, 0.0);
        if known.a > 0.0 {
            picture = mix(clamp(known.rgb, mean - spread, mean + spread), here, 0.1);
        }
    }
    textureStore(out, at, vec4(picture, 1.0));
    textureStore(out_too, at, vec4(picture, 1.0));
}
