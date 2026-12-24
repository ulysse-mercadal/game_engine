@group(0) @binding(1) var<uniform> view: View;
@group(0) @binding(2) var depth: texture_2d<f32>;

// Linear colors: #FF6B76 for the axis X, #6EA4FF for Z.
const AXIS_X: vec3f = vec3f(1.0, 0.1470, 0.1812);
const AXIS_Z: vec3f = vec3f(0.1559, 0.3712, 1.0);
const LINE: vec3f = vec3f(0.35);
// Between the stronger lines, in meters.
const STRONG: f32 = 5.0;
// Where the grid ends, in heights of the eye above the ground.
const REACH: f32 = 30.0;

// Where the line of sight of a pixel goes through the ground, and how far that is. A far
// point has a depth of 0, so its inverse is a direction: this stays precise anywhere.
fn on_ground(screen: vec2f) -> vec4f {
    let direction = (view.inverse * vec4f(screen, 0.0, 1.0)).xyz;
    // Never 0, even when looking at the horizon.
    let slope = select(direction.y, 1e-20, abs(direction.y) < 1e-20);
    let along = -view.position.y / slope;
    return vec4f(view.position + direction * along, along);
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
    let ground = on_ground(vec2f(pixel.x, 1.0 - pixel.y) * 2.0 - 1.0);
    let hit = ground.xyz;
    // The derivatives have to be known before leaving.
    let thin = lines(hit.xz, 1.0, 1.0);
    let strong = lines(hit.xz, STRONG, 1.0);
    let axes = vec2f(axis(hit.z), axis(hit.x));
    let clip = view.projection * vec4f(hit, 1.0);
    let scene = textureLoad(depth, vec2i(pixel * vec2f(textureDimensions(depth))), 0).r;
    let is_seen = ground.w > 0.0 && clip.z < clip.w;
    // The objects on the ground hide it, without flickering.
    if !is_seen || clip.z < scene * 1.0001 * clip.w {
        return over(position, vec4f(0.0));
    }
    let reach = REACH * max(abs(view.position.y), 1.0);
    let fade = 1.0 - smoothstep(0.2, 1.0, distance(hit, view.position) / reach);
    var color = vec4f(LINE, max(0.35 * thin, 0.8 * strong));
    color = mix(color, vec4f(AXIS_X, 1.0), axes.x);
    color = mix(color, vec4f(AXIS_Z, 1.0), axes.y);
    return over(position, vec4f(color.rgb, color.a * fade));
}
