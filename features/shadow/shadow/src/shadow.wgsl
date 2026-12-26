/// Bits of the layers that the light reaches.
@group(0) @binding(1) var<uniform> light_layers: u32;

/// In which order the pixels of a square of 4 x 4 become holes, so that they stay far from each other.
const ORDER = array<f32, 16>(
    0.0, 8.0, 2.0, 10.0,
    12.0, 4.0, 14.0, 6.0,
    3.0, 11.0, 1.0, 9.0,
    15.0, 7.0, 13.0, 5.0,
);

/// Whether light goes through a point of the map. A light only sees one surface at each point, so what lets a part of
/// the light through is full of holes, which disappear when the map is smoothed. The holes of two of them are at the
/// same places, so the shadow of both is the one of the darkest.
///
/// # Arguments
///
/// * `place` - The point, in pixels.
/// * `opacity` - How much light the surface stops, from 0 to 1.
fn is_hole(place: vec2f, opacity: f32) -> bool {
    let pixel = vec2u(place) % 4u;
    return opacity <= (ORDER[pixel.y * 4u + pixel.x] + 0.5) / 16.0;
}

/// Only writes the depth of what the material shows, for the objects that the light reaches.
@fragment
fn fragment(in: Fragment) {
    let point = surface(SurfaceInput(in.position, unit(in.normal), in.uv, in.color));
    if !point.visible || is_hole(in.clip.xy, point.opacity) || (in.layer & light_layers) == 0u {
        discard;
    }
}
