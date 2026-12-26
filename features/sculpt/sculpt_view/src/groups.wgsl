@group(1) @binding(0) var colors: texture_2d<f32>;

struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    /// Place of the object, as the rows of its matrix.
    @location(3) row_x: vec4f,
    @location(4) row_y: vec4f,
    @location(5) row_z: vec4f,
    @location(6) layer: u32,
}

/// A shader that reads the number of the triangle cannot read where the pixel is on every graphics card, so it gets it from
/// the vertices.
struct Fragment {
    @builtin(position) clip: vec4f,
    @location(0) place: vec4f,
}

/// Places a vertex in the image.
@vertex
fn vertex(in: Vertex) -> Fragment {
    let clip = clip_of(in.position, in.row_x, in.row_y, in.row_z);
    return Fragment(clip, clip);
}

/// Gives a triangle the color of its group.
@fragment
fn fragment(
    @location(0) place: vec4f,
    @builtin(primitive_index) triangle: u32,
) -> @location(0) vec4f {
    let seen = place.xyz / place.w;
    let share = seen.xy * vec2f(0.5, -0.5) + 0.5;
    let pixel = share * vec2f(textureDimensions(depth));
    if is_behind(vec4f(pixel, seen.z, 1.0)) {
        discard;
    }
    let width = textureDimensions(colors).x;
    let color = textureLoad(colors, vec2u(triangle % width, triangle / width), 0);
    return vec4f(color.rgb, 1.0);
}
