import package::sun::Sun;

@group(0) @binding(0) var<storage, read> sun: Sun;

@vertex
fn scenery(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    let at = sun.scenery_from_world * vec4(position, 1.0);
    return vec4(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, at.z, 1.0);
}

/// The maps of the karts are side by side.
@vertex
fn kart(
    @location(0) position: vec3<f32>,
    @builtin(instance_index) kart: u32,
) -> @builtin(position) vec4<f32> {
    let at = (sun.karts[kart] * vec4(position, 0.0)).xyz / sun.kart_reach;
    let karts = f32(arrayLength(&sun.karts));
    let across = (at.x * 0.5 + 0.5 + f32(kart)) / karts;
    return vec4(across * 2.0 - 1.0, at.y, 0.5 - at.z * 0.5, 1.0);
}
