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
    count: u32,
    all: array<Light, 64>,
    shadows: array<Shadow, 40>,
}

@group(0) @binding(1) var<uniform> lights: Lights;
@group(0) @binding(5) var light_masks: texture_2d_array<f32>;
@group(0) @binding(6) var mask_sampler: sampler;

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
