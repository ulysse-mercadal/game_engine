@group(0) @binding(0) var below: texture_2d<f32>;

/// A triangle that covers the whole image.
@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
}

/// The image as it is.
@fragment
fn copy(@builtin(position) position: vec4f) -> @location(0) vec4f {
    return textureLoad(below, vec2i(position.xy), 0);
}

/// The image, with a color over it that may let it through.
///
/// # Arguments
///
/// * `position` - Where the pixel is, from the top left.
/// * `color` - The color, with how much it hides.
fn over(position: vec4f, color: vec4f) -> vec4f {
    let old = textureLoad(below, vec2i(position.xy), 0);
    return vec4f(mix(old.rgb, color.rgb, color.a), old.a);
}

/// Where a pixel is in the image, from (0, 0) at the top left to (1, 1).
///
/// # Arguments
///
/// * `position` - Where the pixel is, from the top left.
fn place(position: vec4f) -> vec2f {
    return position.xy / vec2f(textureDimensions(below));
}
