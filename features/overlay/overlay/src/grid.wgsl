@group(0) @binding(1) var<uniform> view: View;
@group(0) @binding(2) var depth: texture_2d<f32>;

// Linear colors: #FF6B76 for the axis X, #D4D84A for
// Y, #6EA4FF for Z.
const AXIS_X: vec3f = vec3f(1.0, 0.1470, 0.1812);
const AXIS_Y: vec3f = vec3f(0.6584, 0.6867, 0.0685);
const AXIS_Z: vec3f = vec3f(0.1559, 0.3712, 1.0);
const LINE: vec3f = vec3f(0.35);
// Between the stronger lines, in meters.
const STRONG: f32 = 5.0;
// Where the grid ends in perspective, in heights of the eye above the ground.
const REACH: f32 = 30.0;

struct Ray {
    origin: vec3f,
    direction: vec3f,
}

// What a pixel of the image looks at.
fn ray(screen: vec2f) -> Ray {
    if view.is_perspective > 0.0 {
        // A depth of 0 is infinitely far, so its inverse is a direction: this stays precise
        // anywhere.
        return Ray(view.position, (view.inverse * vec4f(screen, 0.0, 1.0)).xyz);
    }
    return Ray((view.inverse * vec4f(screen, 1.0, 1.0)).xyz, view.forward);
}

// The axis that the grid is perpendicular to. It is on the ground, except for a plan seen
// from the front or the side.
fn normal_axis() -> u32 {
    let forward = abs(view.forward);
    if view.is_perspective > 0.0 || forward.y > 0.001 {
        return 1u;
    }
    return select(2u, 0u, forward.x > forward.z);
}

// How much of a pixel the lines of a grid cover. `width` is in pixels.
fn lines(place: vec2f, step: f32, width: f32) -> f32 {
    let size = max(fwidth(place / step), vec2f(1e-6));
    let distance = abs(fract(place / step - 0.5) - 0.5) / size;
    let line = saturate(vec2f(width * 0.5 + 0.5) - distance);
    // Closer to each other than a few pixels, lines would only be noise.
    let room = saturate(1.0 / size / 4.0 - 0.5);
    return max(line.x * room.x, line.y * room.y);
}

fn axis(distance: f32) -> f32 {
    return saturate(1.25 - abs(distance) / max(fwidth(distance), 1e-6));
}

@fragment
fn fragment(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let pixel = place(position);
    let ray = ray(vec2f(pixel.x, 1.0 - pixel.y) * 2.0 - 1.0);
    let normal = normal_axis();
    let right = (normal + 1u) % 3u;
    let up = (normal + 2u) % 3u;
    // Never 0, even when looking at the horizon.
    let steep = ray.direction[normal];
    let slope = select(steep, 1e-20, abs(steep) < 1e-20);
    let along = -ray.origin[normal] / slope;
    let hit = ray.origin + ray.direction * along;
    let point = vec2f(hit[right], hit[up]);
    // The derivatives have to be known before leaving.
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

// Whether the eye can see a point of the grid, in front of the objects.
fn is_seen(point: vec3f, pixel: vec2f) -> bool {
    let clip = view.projection * vec4f(point, 1.0);
    let scene = textureLoad(depth, vec2i(pixel * vec2f(textureDimensions(depth))), 0).r;
    // The objects on the ground hide it, without flickering. The depth of a plan changes
    // by the same amount for each meter.
    let closest = select(scene + 2e-6, scene * 1.0001, view.is_perspective > 0.0);
    // Behind the eye, the first one is false.
    return clip.z < clip.w && clip.z >= closest * clip.w;
}

fn fade(point: vec3f) -> f32 {
    if view.is_perspective == 0.0 {
        return 1.0;
    }
    let reach = REACH * max(abs(view.position.y), 1.0);
    return 1.0 - smoothstep(0.2, 1.0, distance(point, view.position) / reach);
}
