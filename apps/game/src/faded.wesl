import bevy_ui_render::ui_vertex_output::UiVertexOutput;

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var closest: sampler;
@group(1) @binding(2) var<uniform> cover: f32;

/// How much is left of the colours, and of the light.
const SATURATION: f32 = 0.45;
const LIGHT: f32 = 0.93;
const GAMMA: f32 = 2.2;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let half = 0.5 * in.size;
    let radius = in.border_radius_x.x;
    let q = abs(in.uv * in.size - half) - half + radius;
    let away = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - radius;
    let seen = textureSample(picture, closest, in.uv).rgb;
    let color = pow(seen, vec3(1.0 / GAMMA));
    let grey = dot(color, vec3(0.2126, 0.7152, 0.0722));
    let faded = LIGHT * mix(vec3(grey), color, SATURATION);
    return vec4(pow(faded, vec3(GAMMA)), cover * clamp(0.5 - away, 0.0, 1.0));
}
