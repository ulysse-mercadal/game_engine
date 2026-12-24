@group(0) @binding(0) var image: texture_2d<f32>;

@vertex
fn cover_screen(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
}

/// Linear light to sRGB.
fn encode(color: vec3f) -> vec3f {
    let low = color * 12.92;
    let high = 1.055 * pow(color, vec3f(1.0 / 2.4)) - 0.055;
    return select(high, low, color <= vec3f(0.0031308));
}

@fragment
fn present(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let color = textureLoad(image, vec2u(position.xy), 0);
    return vec4f(encode(clamp(color.rgb, vec3f(0.0), vec3f(1.0))), 1.0);
}
