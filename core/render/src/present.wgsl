@group(0) @binding(0) var image: texture_2d<f32>;

struct Corner {
    @builtin(position) position: vec4f,
    /// In the image, from the top left corner.
    @location(0) place: vec2f,
}

/// A triangle that covers the whole image.
@vertex
fn cover_screen(@builtin(vertex_index) index: u32) -> Corner {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Corner;
    out.position = vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
    out.place = vec2f(corner.x, 1.0 - corner.y);
    return out;
}

/// Linear light to sRGB.
///
/// # Arguments
///
/// * `color` - The color, as light, from 0 to 1.
fn encode(color: vec3f) -> vec3f {
    let low = color * 12.92;
    let high = 1.055 * pow(color, vec3f(1.0 / 2.4)) - 0.055;
    return select(high, low, color <= vec3f(0.0031308));
}

/// Shows the image on the whole screen, stretched to its size.
@fragment
fn present(in: Corner) -> @location(0) vec4f {
    let size = textureDimensions(image);
    let pixel = min(vec2u(in.place * vec2f(size)), size - 1u);
    let color = textureLoad(image, pixel, 0);
    return vec4f(encode(clamp(color.rgb, vec3f(0.0), vec3f(1.0))), 1.0);
}
