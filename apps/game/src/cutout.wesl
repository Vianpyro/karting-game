import bevy_ui_render::ui_vertex_output::UiVertexOutput;

/// Lengths are in pixels, from the corner of the node.
struct Cut {
    color: vec4<f32>,
    shadow: vec4<f32>,
    /// Left, top, right and bottom.
    sheet: vec4<f32>,
    hole: vec4<f32>,
    /// Of the two upper corners of the sheet, and of the hole.
    radii: vec2<f32>,
    /// How far down the shadow falls, and how blurred it is.
    fall: vec2<f32>,
}

@group(1) @binding(0) var<uniform> cut: Cut;

/// How far a point is from a rounded rectangle, negative inside.
fn away(at: vec2<f32>, place: vec4<f32>, radius: f32) -> f32 {
    let half = 0.5 * (place.zw - place.xy);
    let q = abs(at - place.xy - half) - half + radius;
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn cover(at: vec2<f32>, place: vec4<f32>, radius: f32) -> f32 {
    return clamp(0.5 - away(at, place, radius), 0.0, 1.0);
}

/// The share of a blurred edge that is reached this far inside of it.
fn blurred(inside: vec2<f32>) -> vec2<f32> {
    let x = inside / max(cut.fall.y, 0.01);
    // Close to the integral of the bell curve.
    return 1.0 / (1.0 + exp(-1.7 * x));
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let at = in.uv * in.size;
    let radius = select(0.0, cut.radii.x, at.y < 0.5 * (cut.sheet.y + cut.sheet.w));
    let inside = cover(at, cut.sheet, radius);
    let open = cover(at, cut.hole, cut.radii.y);
    let paper = cut.color.a * inside * (1.0 - open);
    let fallen = at - vec2(0.0, cut.fall.x);
    let edges = blurred(fallen - cut.sheet.xy) * blurred(cut.sheet.zw - fallen);
    let shade = cut.shadow.a * edges.x * edges.y * (1.0 - inside);
    let alpha = paper + shade;
    let color = cut.color.rgb * paper + cut.shadow.rgb * shade;
    return vec4(color / max(alpha, 1e-4), alpha);
}
