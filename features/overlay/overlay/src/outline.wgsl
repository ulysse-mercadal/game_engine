@group(0) @binding(0) var mask: texture_2d<f32>;

// In pixels.
const WIDTH: i32 = 2;
// The image takes linear colors: #2BD96A, and white.
const SELECTED: vec3f = vec3f(0.0242, 0.6939, 0.1441);
const HOVERED: vec3f = vec3f(1.0);

@fragment
fn fragment(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(position.xy);
    let last = vec2i(textureDimensions(mask)) - 1;
    let here = textureLoad(mask, pixel, 0).rg;
    var around = vec2f(0.0);
    for (var y = -WIDTH; y <= WIDTH; y++) {
        for (var x = -WIDTH; x <= WIDTH; x++) {
            // Softer at the end, for a line without steps.
            let part = saturate(f32(WIDTH) + 0.5 - length(vec2f(f32(x), f32(y))));
            let other = clamp(pixel + vec2i(x, y), vec2i(0), last);
            around = max(around, part * textureLoad(mask, other, 0).rg);
        }
    }
    let line = around * (1.0 - here);
    if line.r > 0.0 {
        return vec4f(SELECTED, line.r);
    }
    return vec4f(HOVERED, line.g);
}
