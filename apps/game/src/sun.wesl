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

/// AgX with some contrast, after https://iolite-engine.com/blog_posts/minimal_agx_implementation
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
    // Within a fifth of a level of the screen from the curve of that page to the power 1.25:
    // 15.5 x^6 - 40.14 x^5 + 31.96 x^4 - 6.868 x^3 + 0.4298 x^2 + 0.1191 x - 0.00232
    let firm = x * x * (0.8002048 + x * (-5.746086 + x * (14.44956
        + x * (4.841144 + x * (-27.78261 + x * 14.43669)))));
    let grey = dot(firm, vec3(0.2126, 0.7152, 0.0722));
    let vivid = source * (grey + (firm - grey) * 1.12);
    // The power 2.2, within a third of a level.
    let v = saturate(vivid);
    return v * v * (0.5284552 + v * (1.15628 + v * (-1.173566 + v * 0.4913879)));
}
