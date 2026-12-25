struct Corner {
    @builtin(position) position: vec4f,
    /// From (0, 0) at the top left to (1, 1) at the bottom right.
    @location(0) uv: vec2f,
}

/// A triangle that covers the whole image, without any vertex buffer.
@vertex
fn fullscreen(@builtin(vertex_index) index: u32) -> Corner {
    let uv = vec2f(vec2u((index << 1u) & 2u, index & 2u));
    return Corner(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}
