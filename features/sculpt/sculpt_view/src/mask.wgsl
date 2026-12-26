@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var depth: texture_2d<f32>;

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

/// Places a vertex in the world.
@vertex
fn vertex(in: Vertex) -> Fragment {
    let local = vec4f(in.position, 1.0);
    let position = vec3f(dot(in.row_x, local), dot(in.row_y, local), dot(in.row_z, local));
    let clip = view.projection * vec4f(position, 1.0);
    return Fragment(clip, in.mask);
}

/// What is left of the light of the scene where a vertex is fully protected.
const DARKEST: f32 = 0.3;

/// Makes the surface darker with its mask, in an image that is multiplied by this.
///
/// A small margin on the depth keeps the surface from hiding itself. It is added in a plan, where
/// the depth changes by the same amount for each meter, and multiplied with perspective, where it
/// does not.
@fragment
fn fragment(in: Fragment) -> @location(0) vec4f {
    let surface = textureLoad(depth, vec2i(in.clip.xy), 0).r;
    let moved = select(in.clip.z + 2e-6, in.clip.z * 1.0002, view.is_perspective > 0.0);
    if moved < surface {
        discard;
    }
    return vec4f(vec3f(mix(1.0, DARKEST, saturate(in.mask))), 1.0);
}
