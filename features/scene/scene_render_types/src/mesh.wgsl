@group(0) @binding(0) var<uniform> view: View;

struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    /// Place of the object, as the rows of its matrix.
    @location(3) row_x: vec4f,
    @location(4) row_y: vec4f,
    @location(5) row_z: vec4f,
    /// Bit of the layer of the object.
    @location(6) layer: u32,
}

struct Fragment {
    @builtin(position) clip: vec4f,
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) @interpolate(flat, either) layer: u32,
}

/// Places a vertex in the world. Normals follow the cofactors of the matrix, so that they stay
/// perpendicular to the surface when the scale is not the same on each axis.
@vertex
fn vertex(in: Vertex) -> Fragment {
    let local = vec4f(in.position, 1.0);
    let position = vec3f(dot(in.row_x, local), dot(in.row_y, local), dot(in.row_z, local));
    let determinant = dot(in.row_x.xyz, cross(in.row_y.xyz, in.row_z.xyz));
    let mirror = select(1.0, -1.0, determinant < 0.0);
    let normal = mirror * vec3f(
        dot(cross(in.row_y.xyz, in.row_z.xyz), in.normal),
        dot(cross(in.row_z.xyz, in.row_x.xyz), in.normal),
        dot(cross(in.row_x.xyz, in.row_y.xyz), in.normal),
    );
    let clip = view.projection * vec4f(position, 1.0);
    return Fragment(clip, position, normal, in.uv, in.layer);
}

/// Gives a normal a length of 1. A mesh can have vertices without a normal: it stays 0, and
/// nothing lights them.
///
/// # Arguments
///
/// * `normal` - The normal, of any length.
fn unit(normal: vec3f) -> vec3f {
    return normal / max(length(normal), 1e-20);
}
