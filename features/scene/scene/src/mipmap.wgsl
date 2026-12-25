@group(0) @binding(0) var larger: texture_2d<f32>;
@group(0) @binding(1) var smooth_pixels: sampler;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

/// A triangle that covers the whole image.
@vertex
fn vertex(@builtin(vertex_index) index: u32) -> Corner {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return Corner(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

/// Reads between four pixels, which gives their average. It is not exact when a side is odd,
/// but close enough for something seen from far away.
@fragment
fn fragment(in: Corner) -> @location(0) vec4f {
    return textureSample(larger, smooth_pixels, in.uv);
}
