@group(0) @binding(1) var<uniform> view: View;
@group(0) @binding(2) var depth: texture_2d<f32>;

/// Linear color, #FF6B76.
const AXIS_X: vec3f = vec3f(1.0, 0.1470, 0.1812);
/// Linear color, #D4D84A.
const AXIS_Y: vec3f = vec3f(0.6584, 0.6867, 0.0685);
/// Linear color, #6EA4FF.
const AXIS_Z: vec3f = vec3f(0.1559, 0.3712, 1.0);
const LINE: vec3f = vec3f(0.35);
/// Between the stronger lines, in meters.
const STRONG: f32 = 5.0;
/// Where the grid ends in perspective, in heights of the eye above the ground.
const REACH: f32 = 30.0;

struct Ray {
    origin: vec3f,
    direction: vec3f,
}

/// What a pixel of the image looks at. With perspective, the direction is the inverse of a
/// depth of 0, which is infinitely far: this stays precise anywhere.
///
/// # Arguments
///
/// * `screen` - Where the pixel is, from -1 to 1 each way.
fn ray(screen: vec2f) -> Ray {
    if view.is_perspective > 0.0 {
        return Ray(view.position, (view.inverse * vec4f(screen, 0.0, 1.0)).xyz);
    }
    return Ray((view.inverse * vec4f(screen, 1.0, 1.0)).xyz, view.forward);
}

/// The axis that the grid is perpendicular to. It is on the ground, except for a plan seen from
/// the front or the side.
fn normal_axis() -> u32 {
    let forward = abs(view.forward);
    if view.is_perspective > 0.0 || forward.y > 0.001 {
        return 1u;
    }
    return select(2u, 0u, forward.x > forward.z);
}

/// How much of a pixel the lines of a grid cover, from 0 to 1. Lines that are only a few pixels
/// apart fade out, since they would only be noise.
///
/// # Arguments
///
/// * `place` - A point of the grid, in meters.
/// * `step` - Distance between the lines, in meters.
/// * `width` - The one of a line, in pixels.
fn lines(place: vec2f, step: f32, width: f32) -> f32 {
    let size = max(fwidth(place / step), vec2f(1e-6));
    let distance = abs(fract(place / step - 0.5) - 0.5) / size;
    let line = saturate(vec2f(width * 0.5 + 0.5) - distance);
    let room = saturate(1.0 / size / 4.0 - 0.5);
    return max(line.x * room.x, line.y * room.y);
}

/// How much of a pixel an axis covers, from 0 to 1.
///
/// # Arguments
///
/// * `distance` - Distance to the axis, in meters.
fn axis(distance: f32) -> f32 {
    return saturate(1.25 - abs(distance) / max(fwidth(distance), 1e-6));
}

/// How fast a ray goes to the grid. Never 0, even when it looks at the horizon.
///
/// # Arguments
///
/// * `ray` - The ray.
/// * `normal` - The axis that the grid is perpendicular to.
fn steep(ray: Ray, normal: u32) -> f32 {
    let speed = ray.direction[normal];
    return select(speed, 1e-20, abs(speed) < 1e-20);
}

/// Draws the grid over the image, with the colors of its axes. The lines are computed even
/// where the grid is hidden, because the neighbor pixels need them.
@fragment
fn fragment(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let pixel = place(position);
    let ray = ray(vec2f(pixel.x, 1.0 - pixel.y) * 2.0 - 1.0);
    let normal = normal_axis();
    let right = (normal + 1u) % 3u;
    let up = (normal + 2u) % 3u;
    let along = -ray.origin[normal] / steep(ray, normal);
    let hit = ray.origin + ray.direction * along;
    let point = vec2f(hit[right], hit[up]);
    let thin = lines(point, 1.0, 1.0);
    let strong = lines(point, STRONG, 1.0);
    let axes = vec2f(axis(point.y), axis(point.x));
    if !is_seen(hit, pixel) {
        return over(position, vec4f(0.0));
    }
    var colors = array(AXIS_X, AXIS_Y, AXIS_Z);
    var color = vec4f(LINE, max(0.35 * thin, 0.8 * strong));
    color = mix(color, vec4f(colors[right], 1.0), axes.x);
    color = mix(color, vec4f(colors[up], 1.0), axes.y);
    return over(position, vec4f(color.rgb, color.a * fade(hit)));
}

/// Whether the eye can see a point of the grid, in front of the objects.
///
/// The objects on the ground hide it, without flickering: the depth of a plan changes by the
/// same amount for each meter, and not with perspective. What is behind the eye is not seen.
///
/// # Arguments
///
/// * `point` - The point, in the world.
/// * `pixel` - Where it is in the image, from 0 to 1.
fn is_seen(point: vec3f, pixel: vec2f) -> bool {
    let clip = view.projection * vec4f(point, 1.0);
    let scene = textureLoad(depth, vec2i(pixel * vec2f(textureDimensions(depth))), 0).r;
    let closest = select(scene + 2e-6, scene * 1.0001, view.is_perspective > 0.0);
    return clip.z < clip.w && clip.z >= closest * clip.w;
}

/// How much of the grid is left at a point, from 0 to 1. Far away, it disappears.
///
/// # Arguments
///
/// * `point` - The point, in the world.
fn fade(point: vec3f) -> f32 {
    if view.is_perspective == 0.0 {
        return 1.0;
    }
    let reach = REACH * max(abs(view.position.y), 1.0);
    return 1.0 - smoothstep(0.2, 1.0, distance(point, view.position) / reach);
}
