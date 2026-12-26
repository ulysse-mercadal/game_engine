struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    /// Place of the object, as the rows of its matrix.
    @location(3) row_x: vec4f,
    @location(4) row_y: vec4f,
    @location(5) row_z: vec4f,
    @location(6) layer: u32,
    @location(7) mask: f32,
}

struct Fragment {
    @builtin(position) clip: vec4f,
    @location(0) mask: f32,
}

/// Places a vertex in the image.
@vertex
fn vertex(in: Vertex) -> Fragment {
    return Fragment(clip_of(in.position, in.row_x, in.row_y, in.row_z), in.mask);
}

/// What is left of the light of the scene where a vertex is fully protected.
const DARKEST: f32 = 0.3;

/// Makes the surface darker with its mask.
@fragment
fn fragment(in: Fragment) -> @location(0) vec4f {
    if is_behind(in.clip) {
        discard;
    }
    return vec4f(vec3f(mix(1.0, DARKEST, saturate(in.mask))), 1.0);
}
