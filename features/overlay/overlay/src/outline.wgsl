@group(0) @binding(1) var mask: texture_2d<f32>;

/// In pixels.
const WIDTH: i32 = 2;
/// #2BD96A, as the linear color that the image takes.
const SELECTED: vec3f = vec3f(0.0242, 0.6939, 0.1441);
/// White, as the linear color that the image takes.
const HOVERED: vec3f = vec3f(1.0);

/// Draws a line around what the mask has, softer at the end so that it has no steps. The mask
/// can be smaller or larger than the image.
@fragment
fn fragment(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let size = vec2i(textureDimensions(mask));
    let last = size - 1;
    let pixel = vec2i(place(position) * vec2f(size));
    let here = textureLoad(mask, pixel, 0).rg;
    var around = vec2f(0.0);
    for (var y = -WIDTH; y <= WIDTH; y++) {
        for (var x = -WIDTH; x <= WIDTH; x++) {
            let part = saturate(f32(WIDTH) + 0.5 - length(vec2f(f32(x), f32(y))));
            let other = clamp(pixel + vec2i(x, y), vec2i(0), last);
            around = max(around, part * textureLoad(mask, other, 0).rg);
        }
    }
    let line = around * (1.0 - here);
    if line.r > 0.0 {
        return over(position, vec4f(SELECTED, line.r));
    }
    return over(position, vec4f(HOVERED, line.g));
}
