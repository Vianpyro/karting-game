/// Cells of the grid on each side.
const CELLS: u32 = 64;
/// As in the crate `track`.
const GRID_PLACES: u32 = 10;

/// The light of a race as sunlight.rs writes it.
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
    /// How many karts their map has room for.
    count: f32,
    /// Where the sun is.
    way: vec3<f32>,
    /// What the headlights light up: nothing, the road or everything.
    headlights: f32,
    color: vec4<f32>,
    /// What a surface gets from above, and from below.
    sky: vec4<f32>,
    ground: vec4<f32>,
    /// The colour of the fixed lamps, and of the headlights.
    lamps: vec4<f32>,
    beams: vec4<f32>,
    /// From the model of each kart to metres seen from the sun. The last row holds how open the
    /// place of the kart is, how much light its lamps give, how much it glows and how much of it a
    /// sieve leaves.
    karts: array<mat4x4<f32>, GRID_PLACES>,
    /// For the headlights of each kart: how far a point is to the side of their beam, above its
    /// middle and ahead of them, then where they are.
    beam_from_world: array<mat4x4<f32>, GRID_PLACES>,
    /// Bits for each cell of a grid on the map of the scenery: the karts whose box touches it, then
    /// those whose headlights do.
    cells: array<vec4<u32>, CELLS * CELLS / 4>,
}
