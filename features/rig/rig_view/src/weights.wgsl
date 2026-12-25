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
    @location(7) weight: f32,
}

struct Fragment {
    @builtin(position) clip: vec4f,
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) weight: f32,
}

/// Places a vertex in the world. Normals follow the cofactors of the matrix, like in the image
/// of the scene.
@vertex
fn vertex(in: Vertex) -> Fragment {
    let local = vec4f(in.position, 1.0);
    let position = vec3f(dot(in.row_x, local), dot(in.row_y, local), dot(in.row_z, local));
    let normal = vec3f(
        dot(cross(in.row_y.xyz, in.row_z.xyz), in.normal),
        dot(cross(in.row_z.xyz, in.row_x.xyz), in.normal),
        dot(cross(in.row_x.xyz, in.row_y.xyz), in.normal),
    );
    let clip = view.projection * vec4f(position, 1.0);
    return Fragment(clip, position, normal, in.weight);
}

/// How bright the sides that turn away from the eye are.
const DARKEST: f32 = 0.35;

/// From blue for nothing, through green for a half, to red for everything.
///
/// # Arguments
///
/// * `weight` - The weight, from 0 to 1.
fn ramp(weight: f32) -> vec3f {
    let turned = 4.0 * saturate(weight);
    return saturate(vec3f(turned - 2.0, 2.0 - abs(turned - 2.0), 2.0 - turned));
}

/// Colors the surface with its weights, darker on the sides.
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
    let normal = in.normal / max(length(in.normal), 1e-20);
    let facing = abs(dot(normal, towards_eye(view, in.position)));
    return vec4f(ramp(in.weight) * mix(DARKEST, 1.0, facing), 1.0);
}
