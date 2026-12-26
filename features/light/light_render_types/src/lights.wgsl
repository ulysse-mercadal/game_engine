struct Light {
    /// Position of a point, or direction in which the light goes.
    place: vec3f,
    /// 0 for a directional light.
    range: f32,
    color: vec3f,
    /// Of the ball that shines.
    radius: f32,
    /// Bits of the layers that it lights.
    layers: u32,
    /// Of its shadows.
    first_map: u32,
    map_count: u32,
    /// Layer of its mask, from 1. 0 without a mask.
    mask: u32,
    /// Quaternion from the scene to the light.
    turn: vec4f,
}

struct Lights {
    /// The distance where the first slice of cells starts, or its logarithm in perspective.
    start: f32,
    /// How many slices there are for each unit of the same.
    scale: f32,
    /// How many lights to look at everywhere. They are the first ones.
    suns: u32,
    shadows: array<Shadow, 40>,
}

@group(0) @binding(1) var<uniform> lights: Lights;
@group(0) @binding(5) var light_masks: texture_2d_array<f32>;
@group(0) @binding(6) var mask_sampler: sampler;
@group(0) @binding(7) var light_table: texture_2d<u32>;
@group(0) @binding(8) var cell_table: texture_2d<u32>;

/// Columns, rows and slices of the cells in front of the eye.
const GRID = vec3u(16u, 9u, 24u);
/// Of the textures above, in pixels.
const TABLE_WIDTH = 2048u;
/// How many pixels a light takes.
const LIGHT_PIXELS = 4u;

/// The lights that may reach a point.
struct Around {
    /// The first of them in the cells.
    first: u32,
    /// How many there are, with those to look at everywhere.
    count: u32,
}

/// Reads a number of the cells.
///
/// # Arguments
///
/// * `index` - Its place.
fn cell_number(index: u32) -> u32 {
    return textureLoad(cell_table, vec2u(index % TABLE_WIDTH, index / TABLE_WIDTH), 0).r;
}

/// Finds the lights that may reach a point.
///
/// # Arguments
///
/// * `position` - The point, in the world.
fn lights_around(position: vec3f) -> Around {
    let ahead = dot(position - view.position, view.forward);
    let depth = select(ahead, log(max(ahead, 1e-20)), view.is_perspective > 0.0);
    let slice = max((depth - lights.start) * lights.scale, 0.0);
    if slice >= f32(GRID.z) {
        return Around(0u, lights.suns);
    }
    let clip = view.projection * vec4f(position, 1.0);
    let place = saturate(clip.xy / clip.w * 0.5 + 0.5) * vec2f(GRID.xy);
    let tile = min(vec2u(place), GRID.xy - 1u);
    let cell = (u32(slice) * GRID.y + tile.y) * GRID.x + tile.x;
    let first = cell_number(2u * cell);
    return Around(first, lights.suns + cell_number(2u * cell + 1u) - first);
}

/// Reads one of the lights that may reach a point.
///
/// # Arguments
///
/// * `around` - All of them.
/// * `index` - Which one, from 0.
fn light_around(around: Around, index: u32) -> Light {
    var number = index;
    if index >= lights.suns {
        let cells = 2u * GRID.x * GRID.y * GRID.z;
        number = cell_number(cells + around.first + index - lights.suns);
    }
    let first = number * LIGHT_PIXELS;
    let corner = vec2u(first % TABLE_WIDTH, first / TABLE_WIDTH);
    let place = bitcast<vec4f>(textureLoad(light_table, corner, 0));
    let color = bitcast<vec4f>(textureLoad(light_table, corner + vec2u(1u, 0u), 0));
    let numbers = textureLoad(light_table, corner + vec2u(2u, 0u), 0);
    var turn = vec4f(0.0);
    if numbers.w > 0u {
        turn = bitcast<vec4f>(textureLoad(light_table, corner + vec2u(3u, 0u), 0));
    }
    return Light(
        place.xyz, place.w, color.xyz, color.w, numbers.x, numbers.y, numbers.z, numbers.w, turn,
    );
}

struct Incoming {
    /// Towards the light.
    direction: vec3f,
    color: vec3f,
    /// Radius of the light as seen from a distance of 1.
    size: f32,
}

/// The light that comes to a point, without shadows. It falls smoothly to 0 at the end of the
/// range, and nothing is closer than the surface of the light.
///
/// # Arguments
///
/// * `light` - The light.
/// * `position` - The point, in the world.
fn incoming(light: Light, position: vec3f) -> Incoming {
    if light.range == 0.0 {
        return Incoming(-light.place, light.color, 0.0);
    }
    let offset = light.place - position;
    let closest = max(light.radius * light.radius, 0.0001);
    let distance_squared = max(dot(offset, offset), closest);
    let ratio = distance_squared / (light.range * light.range);
    let window = saturate(1.0 - ratio * ratio);
    let fading = window * window / distance_squared;
    let distance = sqrt(distance_squared);
    return Incoming(offset / max(length(offset), 0.0001), light.color * fading, light.radius / distance);
}

/// The part of a light that goes through its mask. Right above and right below the light, any
/// angle of the mask will do.
///
/// # Arguments
///
/// * `light` - The light.
/// * `position` - The point that it lights, in the world.
/// * `width` - How far a pixel of the screen goes on the surface, in meters.
fn through_mask(light: Light, position: vec3f, width: f32) -> vec3f {
    if light.mask == 0u {
        return vec3f(1.0);
    }
    let offset = position - light.place;
    let distance = max(length(offset), 0.0001);
    let turn = light.turn.xyz;
    let half_turned = cross(turn, offset) + light.turn.w * offset;
    let seen = (offset + 2.0 * cross(turn, half_turned)) / distance;
    let half_circle = 3.14159265;
    let ahead = select(-seen.z, 1.0, seen.x == 0.0 && seen.z == 0.0);
    let place = vec2f(
        atan2(seen.x, ahead) / (2.0 * half_circle) + 0.5,
        acos(clamp(seen.y, -1.0, 1.0)) / half_circle,
    );
    let covered = width / distance / half_circle * f32(textureDimensions(light_masks).y);
    let level = log2(max(covered, 1.0));
    return textureSampleLevel(light_masks, mask_sampler, place, light.mask - 1u, level).rgb;
}
