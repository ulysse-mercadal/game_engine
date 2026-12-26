@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var blended: sampler;

/// An edge must be stronger than this part of the brightest pixel around it.
const LEAST_CONTRAST: f32 = 0.125;
/// It must also be stronger than this: nobody sees the others in the dark.
const LEAST_CONTRAST_IN_THE_DARK: f32 = 0.04;
/// How much a point that is alone goes into what surrounds it.
const SOFTNESS: f32 = 0.75;
/// How far each step goes along an edge, in pixels.
const STEPS = array<f32, 9>(1.0, 1.0, 1.0, 1.0, 1.5, 2.0, 2.0, 4.0, 8.0);

/// The edge between a pixel and the next one on one side.
struct Edge {
    /// The middle of the edge, in the image.
    place: vec2f,
    /// To the next pixel along the edge.
    along: vec2f,
    /// To the next pixel on the other side.
    across: vec2f,
    /// The brightness between both sides.
    brightness: f32,
    /// How much it changes from one side to the other.
    contrast: f32,
}

/// The end of an edge.
struct End {
    /// How far it is, in pixels.
    distance: f32,
    /// How much brighter it is than the middle of the edge.
    difference: f32,
}

/// How bright a color looks, from 0 to 1.
///
/// # Arguments
///
/// * `color` - The color.
fn brightness_of(color: vec3f) -> f32 {
    return sqrt(dot(color, vec3f(0.299, 0.587, 0.114)));
}

/// How bright a place of the image looks, from 0 to 1.
///
/// # Arguments
///
/// * `place` - The place, from (0, 0) at the top left of the image to (1, 1).
fn brightness(place: vec2f) -> f32 {
    return brightness_of(textureSampleLevel(source, blended, place, 0.0).rgb);
}

/// How bright a pixel looks, from 0 to 1. The closest one is taken outside of the image.
///
/// # Arguments
///
/// * `pixel` - The pixel, from (0, 0) at the top left of the image.
fn pixel_brightness(pixel: vec2i) -> f32 {
    let last = vec2i(textureDimensions(source)) - 1;
    return brightness_of(textureLoad(source, clamp(pixel, vec2i(0), last), 0).rgb);
}

/// How bright the pixels above, on the left, on the right and below are.
///
/// # Arguments
///
/// * `pixel` - The pixel in the middle.
fn sides(pixel: vec2i) -> vec4f {
    return vec4f(
        pixel_brightness(pixel - vec2i(0, 1)),
        pixel_brightness(pixel - vec2i(1, 0)),
        pixel_brightness(pixel + vec2i(1, 0)),
        pixel_brightness(pixel + vec2i(0, 1)),
    );
}

/// How bright a pixel and those around it are. Each column has a row of pixels.
///
/// # Arguments
///
/// * `pixel` - The pixel in the middle.
/// * `middle` - How bright it is.
/// * `cross` - Its [`sides`].
fn neighbors(pixel: vec2i, middle: f32, cross: vec4f) -> mat3x3f {
    let down = vec2i(1, 1);
    let up = vec2i(1, -1);
    return mat3x3f(
        vec3f(pixel_brightness(pixel - down), cross.x, pixel_brightness(pixel + up)),
        vec3f(cross.y, middle, cross.z),
        vec3f(pixel_brightness(pixel - up), cross.w, pixel_brightness(pixel + down)),
    );
}

/// How much the brightness bends from the first of three lines to the last.
///
/// # Arguments
///
/// * `lines` - The lines, with three pixels each.
fn bend(lines: mat3x3f) -> f32 {
    return dot(abs(lines[0] + lines[2] - 2.0 * lines[1]), vec3f(1.0, 2.0, 1.0));
}

/// Finds the side of a pixel that has an edge.
///
/// # Arguments
///
/// * `place` - The pixel.
/// * `size` - The size of a pixel.
/// * `around` - Its neighbors.
fn find_edge(place: vec2f, size: vec2f, around: mat3x3f) -> Edge {
    let columns = transpose(around);
    var edge = Edge(place, vec2f(0.0, size.y), vec2f(size.x, 0.0), 0.0, 0.0);
    var line = around[1];
    if bend(around) >= bend(columns) {
        edge.along = vec2f(size.x, 0.0);
        edge.across = vec2f(0.0, size.y);
        line = columns[1];
    }
    var other = line.z;
    if abs(line.x - line.y) >= abs(line.z - line.y) {
        edge.across = -edge.across;
        other = line.x;
    }
    edge.place += edge.across / 2.0;
    edge.brightness = (line.y + other) / 2.0;
    edge.contrast = abs(line.y - other);
    return edge;
}

/// Follows an edge until it stops.
///
/// # Arguments
///
/// * `edge` - The edge.
/// * `direction` - 1 to follow it, and -1 to go backwards.
fn find_end(edge: Edge, direction: f32) -> End {
    var end = End(0.0, 0.0);
    for (var step = 0; step < 9; step++) {
        end.distance += STEPS[step];
        let place = edge.place + edge.along * direction * end.distance;
        let near = brightness(place - edge.across / 2.0);
        let far = brightness(place + edge.across / 2.0);
        end.difference = (near + far) / 2.0 - edge.brightness;
        if abs(end.difference) >= edge.contrast / 4.0 {
            break;
        }
    }
    return end;
}

/// How far to look across an edge, in pixels: up to a half where the stairs change of step.
///
/// # Arguments
///
/// * `edge` - The edge.
/// * `middle` - How bright the pixel is.
fn shift_along(edge: Edge, middle: f32) -> f32 {
    let before = find_end(edge, -1.0);
    let after = find_end(edge, 1.0);
    let is_before = before.distance < after.distance;
    let closest = min(before.distance, after.distance);
    let difference = select(after.difference, before.difference, is_before);
    if (difference < 0.0) == (middle < edge.brightness) {
        return 0.0;
    }
    return 0.5 - closest / (before.distance + after.distance);
}

/// The same for a pixel that is not like those around it, such as a thin line. There is
/// nothing to do on a straight edge.
///
/// # Arguments
///
/// * `around` - The pixel and its neighbors.
/// * `contrast` - How different they are.
fn shift_alone(around: mat3x3f, contrast: f32) -> f32 {
    let weights = mat3x3f(1.0, 2.0, 1.0, 2.0, 0.0, 2.0, 1.0, 2.0, 1.0);
    var average = 0.0;
    for (var row = 0; row < 3; row++) {
        average += dot(around[row], weights[row]) / 12.0;
    }
    let part = smoothstep(0.0, 1.0, abs(average - around[1].y) / contrast);
    let bends = vec2f(bend(around), bend(transpose(around)));
    let is_bent = saturate(4.0 * min(bends.x, bends.y) / max(max(bends.x, bends.y), 0.001));
    return part * part * is_bent * SOFTNESS;
}

/// Removes the stairs of the edges from a finished image, the way FXAA does: follows each
/// edge to know where its stairs are, and takes a part of the color from the other side. Both
/// images must have the same size.
@fragment
fn main(@builtin(position) position: vec4f, @location(0) place: vec2f) -> @location(0) vec4f {
    let pixel = vec2i(position.xy);
    let color = textureLoad(source, pixel, 0);
    let middle = brightness_of(color.rgb);
    let cross = sides(pixel);
    let brightest = max(middle, max(max(cross.x, cross.y), max(cross.z, cross.w)));
    let darkest = min(middle, min(min(cross.x, cross.y), min(cross.z, cross.w)));
    let contrast = brightest - darkest;
    if contrast < max(LEAST_CONTRAST_IN_THE_DARK, brightest * LEAST_CONTRAST) {
        return color;
    }
    let around = neighbors(pixel, middle, cross);
    let size = 1.0 / vec2f(textureDimensions(source));
    let edge = find_edge(place, size, around);
    let shift = max(shift_along(edge, middle), shift_alone(around, contrast));
    return textureSampleLevel(source, blended, place + edge.across * shift, 0.0);
}
