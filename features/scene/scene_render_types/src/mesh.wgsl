struct View {
    projection: mat4x4f,
    position: vec3f,
    inverse: mat4x4f,
}

@group(0) @binding(0) var<uniform> view: View;

struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    // Place of the object, as the rows of its matrix.
    @location(3) row_x: vec4f,
    @location(4) row_y: vec4f,
    @location(5) row_z: vec4f,
}

struct Fragment {
    @builtin(position) clip: vec4f,
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
}

@vertex
fn vertex(in: Vertex) -> Fragment {
    let local = vec4f(in.position, 1.0);
    let position = vec3f(dot(in.row_x, local), dot(in.row_y, local), dot(in.row_z, local));
    // Normals follow the cofactors of the matrix, so that they stay perpendicular to
    // the surface when the scale is not the same on each axis.
    let determinant = dot(in.row_x.xyz, cross(in.row_y.xyz, in.row_z.xyz));
    let mirror = select(1.0, -1.0, determinant < 0.0);
    let normal = mirror * vec3f(
        dot(cross(in.row_y.xyz, in.row_z.xyz), in.normal),
        dot(cross(in.row_z.xyz, in.row_x.xyz), in.normal),
        dot(cross(in.row_x.xyz, in.row_y.xyz), in.normal),
    );
    return Fragment(view.projection * vec4f(position, 1.0), position, normal, in.uv);
}

// A mesh can have vertices without a normal: nothing lights them.
fn unit(normal: vec3f) -> vec3f {
    return normal / max(length(normal), 1e-20);
}
