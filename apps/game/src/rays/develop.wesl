import package::sun::{GRID_PLACES, Sun};
import bevy_pbr::deferred::types::unpack_24bit_normal;
import bevy_pbr::prepass::bindings::PreviousViewUniforms;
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
/// The normal, the distance, and the mean of the squares of the light. For `compose`, the light of
/// the next picture and for how long it is known.
@group(0) @binding(6) var places: texture_2d<f32>;
@group(0) @binding(7) var last: texture_2d<f32>;
@group(0) @binding(8) var smoothly: sampler;
@group(0) @binding(9) var out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(10) var out_too: texture_storage_2d<rgba16float, write>;
@group(0) @binding(11) var<uniform> before: PreviousViewUniforms;
@group(0) @binding(12) var<uniform> sun: Sun;

/// Pictures that are remembered at most.
const LONGEST: f32 = 48.0;
/// Light brighter than this is a grain more than a lamp.
const DAZZLING: f32 = 40.0;
/// The brightest that a lamp looks.
const GLARE: f32 = 3.0;
const WEIGHTS = array<f32, 3>(0.375, 0.25, 0.0625);

/// Of what is lit, a part of the screen. `compose` makes the whole of it.
fn size() -> vec2<i32> { return vec2<i32>(view.main_pass_viewport.zw); }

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
    let got = max(textureLoad(raw, at, 0).rgb, vec3(0.0)) / paint(at);
    return got * min(1.0, DAZZLING / max(brightness(got), 1e-4));
}

/// From 0 next to a kart, whose shadow moves with it, to 1 where the light hardly changes.
fn calm(world: vec3<f32>) -> f32 {
    let at = (sun.from_world * vec4(world, 1.0)).xyz;
    var away = 1e6;
    for (var kart = 0u; kart < GRID_PLACES; kart++) {
        away = min(away, distance(at, sun.karts[kart][3].xyz));
    }
    return smoothstep(2.0, 5.0, away);
}

/// Adds the new light to what is remembered of the same place.
@compute @workgroup_size(8, 8)
fn remember(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = vec2<i32>(id.xy);
    if any(at >= size()) { return; }
    let z = away(at);
    // What shines gets no light, and would leave a dark place where it was.
    if z == 0.0 || any(shine(at) > vec3(0.0)) {
        textureStore(out, at, vec4(0.0));
        textureStore(out_too, at, vec4(0.0));
        return;
    }
    let N = normal(at);
    var new_light = arrived(at);

    let motion = textureLoad(motions, at, 0).rg * vec2<f32>(size());
    let was = vec2<f32>(at) - motion;
    let uv = (vec2<f32>(at) + 0.5) / vec2<f32>(size());
    let clip = vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, textureLoad(depths, at, 0), 1.0);
    let world = view.world_from_clip * clip;
    let z_before = (before.clip_from_world * vec4(world.xyz / world.w, 1.0)).w;
    let near_enough = 0.1 + 0.02 * z;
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
        // Either it stands still, or it goes along with the camera.
        let missed = min(abs(place.z - z_before), abs(place.z - z));
        if place.z == 0.0 || missed > near_enough { continue; }
        if dot(unpacked(place.xy), N) < 0.85 { continue; }
        let share = mix(1.0 - part, part, vec2<f32>(step));
        let weight = share.x * share.y;
        known += weight * textureLoad(light, source, 0);
        known_square += weight * place.w;
        total += weight;
    }
    // What is seen around, on the same surface.
    var mean = vec3(0.0);
    var squares = vec3(0.0);
    var count = 0.0;
    for (var y = -3; y <= 3; y++) {
        for (var x = -3; x <= 3; x++) {
            let near = at + vec2(x, y);
            // Alone, a point that shines by chance would vouch for itself.
            if x == 0 && y == 0 { continue; }
            if any(near < vec2(0)) || any(near >= size()) || dot(normal(near), N) < 0.85 { continue; }
            if abs(away(near) - z) > 0.2 + 0.1 * z { continue; }
            if any(shine(near) > vec3(0.0)) { continue; }
            let seen = arrived(near);
            mean += seen;
            squares += seen * seen;
            count += 1.0;
        }
    }
    if count == 0.0 {
        mean = new_light;
        squares = new_light * new_light;
        count = 1.0;
    }
    mean /= count;
    let spread = sqrt(max(squares / count - mean * mean, vec3(0.0)));
    let around = brightness(mean) * brightness(mean) + brightness(spread) * brightness(spread);

    new_light = min(new_light, mean + 2.5 * spread + 0.01);
    let square = brightness(new_light) * brightness(new_light);

    var length = 1.0;
    if total > 0.01 {
        known /= total;
        known_square /= total;
        length = min(known.a + 1.0, LONGEST);
        // A shadow that moves leaves a trail unless the memory follows it. Elsewhere, only what
        // chance alone cannot explain changes the memory.
        let slack = mix(vec2(0.4, 0.03), vec2(3.0, 0.1), calm(world.xyz / world.w));
        let sure = slack.x * spread / sqrt(count) + slack.y * mean + 0.005;
        let kept = clamp(known.rgb, mean - sure, mean + sure);
        let moved = abs(brightness(kept) - brightness(known.rgb)) / max(brightness(mean), 0.01);
        length = max(min(length, 6.0), length * (1.0 - saturate(moved)));
        known = vec4(kept, known.a);
    }
    let fresh = 1.0 / length;
    var moment = mix(known_square, square, fresh);
    if length < 8.0 {
        // Too few pictures say nothing sure, and a dark point would trust itself.
        moment = max(moment, around);
    }
    textureStore(out, at, vec4(mix(known.rgb, new_light, fresh), length));
    textureStore(out_too, at, vec4(packed(N), z, moment));
}

/// How much the light of a place still changes by chance.
fn doubt(at: vec2<i32>, first: bool) -> f32 {
    let here = textureLoad(light, at, 0);
    if !first { return here.a; }
    let mean = brightness(here.rgb);
    let spread = max(textureLoad(places, at, 0).w - mean * mean, 0.0);
    return spread / max(here.a, 1.0);
}

/// Mixes the light of neighbours on the same surface, further apart in each turn.
/// After https://cg.ivd.kit.edu/publications/2017/svgf/svgf_preprint.pdf
fn smooth_out(id: vec2<u32>, reach: i32, first: bool) {
    let at = vec2<i32>(id);
    if any(at >= size()) { return; }
    let place = textureLoad(places, at, 0);
    if place.z == 0.0 {
        textureStore(out, at, vec4(0.0));
        if first { textureStore(out_too, at, vec4(0.0)); }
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
    if first {
        // The next picture starts from here.
        textureStore(out_too, at, vec4(sum / total, textureLoad(light, at, 0).a));
    }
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

/// What was there, between its pixels, as sharp as it was.
/// After https://gist.github.com/TheRealMJP/c83b8c0f46b63f3a88a5986f4fa982b1
fn recalled(uv: vec2<f32>) -> vec4<f32> {
    let all = vec2<f32>(textureDimensions(last));
    let at = uv * all;
    let middle = floor(at - 0.5) + 0.5;
    let f = at - middle;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let a = (middle - 1.0) / all;
    let b = (middle + w2 / w12) / all;
    let c = (middle + 2.0) / all;
    let sum = textureSampleLevel(last, smoothly, vec2(b.x, a.y), 0.0) * w12.x * w0.y
        + textureSampleLevel(last, smoothly, vec2(a.x, b.y), 0.0) * w0.x * w12.y
        + textureSampleLevel(last, smoothly, b, 0.0) * w12.x * w12.y
        + textureSampleLevel(last, smoothly, vec2(c.x, b.y), 0.0) * w3.x * w12.y
        + textureSampleLevel(last, smoothly, vec2(b.x, c.y), 0.0) * w12.x * w3.y;
    let whole = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(sum / whole, vec4(0.0));
}

/// Puts the colours back, then builds the whole screen from the last pictures, each drawn from a
/// slightly different place.
@compute @workgroup_size(8, 8)
fn compose(@builtin(global_invocation_id) id: vec3<u32>) {
    let screen = vec2<i32>(textureDimensions(out));
    let at = vec2<i32>(id.xy);
    if any(at >= screen) { return; }
    let uv = (vec2<f32>(at) + 0.5) / vec2<f32>(screen);
    let small = vec2<f32>(size());
    let shift = view.clip_from_view[2].xy * small * vec2(0.5, -0.5);
    let place = uv * small - shift;
    let middle = vec2<i32>(floor(place));
    var here = vec3(0.0);
    var total = 0.0;
    var mean = vec3(0.0);
    var squares = vec3(0.0);
    var closest = middle;
    var nearest = -1.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let near = clamp(middle + vec2(x, y), vec2(0), size() - 1);
            let seen = color(near);
            let away = vec2<f32>(middle + vec2(x, y)) + 0.5 - place;
            let weight = exp(-2.5 * dot(away, away));
            here += weight * seen;
            total += weight;
            mean += seen / 9.0;
            squares += seen * seen / 9.0;
            let depth = textureLoad(depths, near, 0);
            if depth > nearest {
                nearest = depth;
                closest = near;
            }
        }
    }
    here /= total;
    let spread = 1.25 * sqrt(max(squares - mean * mean, vec3(0.0)));
    let was = uv - textureLoad(motions, closest, 0).rg;
    var picture = here;
    if all(was == saturate(was)) {
        let known = recalled(was);
        if known.a > 0.0 {
            // This picture says little of a pixel that lies between its own.
            let away = (fract(place) - 0.5) * vec2<f32>(screen) / small;
            let sure = mix(0.25, 1.0, exp(-2.0 * dot(away, away)));
            // A place just uncovered has another surface in its past.
            let length = textureLoad(places, clamp(middle, vec2(0), size() - 1), 0).a;
            let fresh = max(0.12 * sure, 1.0 / max(length, 1.0));
            picture = mix(clamp(known.rgb, mean - spread, mean + spread), here, fresh);
        }
    }
    textureStore(out, at, vec4(picture, 1.0));
    textureStore(out_too, at, vec4(picture, 1.0));
}

/// The depth of the whole screen, for what is drawn over it.
@fragment
fn deepen(@location(0) uv: vec2<f32>) -> @builtin(frag_depth) f32 {
    return textureLoad(depths, vec2<i32>(uv * vec2<f32>(size())), 0);
}
