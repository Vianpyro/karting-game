/// The sun as sunlight.rs writes it.
struct Sun {
    /// To metres, with z towards the sun.
    from_world: mat4x4<f32>,
    /// To the coordinates and the depth of the map of the scenery.
    scenery_from_world: mat4x4<f32>,
    /// How far a point moves along its normal before the lookup, against shadows on itself.
    scenery_offset: f32,
    kart_offset: f32,
    /// Half the side of the box around a kart.
    kart_reach: f32,
    /// From the model of each kart to metres seen from the sun.
    karts: array<mat4x4<f32>>,
}
