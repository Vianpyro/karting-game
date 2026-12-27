import bevy_pbr::render::mesh_view_bindings::view;

/// As in paint.rs.
struct Dot {
    at: vec3<f32>,
    size: f32,
    face: vec3<f32>,
    /// The views that show it, then its shape in the upper half.
    marks: u32,
    color: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<storage, read> dots: array<Dot>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> shown: u32;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var distances: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var smoothed: sampler;

const EXTENT: f32 = 1.2;
const SHAPES: f32 = 4.0;
const RIM: f32 = 0.16;
/// The ink of paint.rs, in linear light.
const INK: vec3<f32> = vec3(0.0152, 0.0137, 0.0331);

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
}

@vertex
fn vertex(@location(0) corner: vec3<f32>) -> Corner {
    let mark = dots[u32(corner.z)];
    var out: Corner;
    if (mark.marks & shown) == 0u {
        return out;
    }
    // Upright for whoever looks at it, as far as its surface allows.
    let away = mark.at - view.world_position;
    let right = normalize(cross(away, mark.face) + vec3(1e-6, 0.0, 0.0));
    let up = cross(mark.face, right);
    let side = corner.xy * mark.size * EXTENT;
    out.position = view.clip_from_world * vec4(mark.at + right * side.x - up * side.y, 1.0);
    let place = vec2(corner.x, -corner.y) * 0.5 + 0.5;
    out.at = vec2((place.x + f32(mark.marks >> 16u)) / SHAPES, place.y);
    out.color = mark.color;
    return out;
}

@fragment
fn fragment(in: Corner) -> @location(0) vec4<f32> {
    let away = textureSample(distances, smoothed, in.at).r * 2.0 - 1.0;
    let pixel = max(fwidth(away), 1e-4);
    let whole = saturate(0.5 - away / pixel);
    let inside = saturate(0.5 - (away + RIM) / pixel);
    return vec4(mix(INK, in.color.rgb, inside), whole * in.color.a);
}
