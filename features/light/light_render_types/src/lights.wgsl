struct Light {
    // Position of a point, or direction in which the light goes.
    place: vec3f,
    // 0 for a directional light.
    range: f32,
    color: vec3f,
    // Of the ball that shines.
    radius: f32,
    // Bits of the layers that it lights.
    layers: u32,
    // Of its shadows.
    first_map: u32,
    map_count: u32,
}

struct Lights {
    count: u32,
    all: array<Light, 64>,
    shadows: array<Shadow, 40>,
}

@group(0) @binding(1) var<uniform> lights: Lights;

struct Incoming {
    // Towards the light.
    direction: vec3f,
    color: vec3f,
    // Radius of the light as seen from a distance of 1.
    size: f32,
}

fn incoming(light: Light, position: vec3f) -> Incoming {
    if light.range == 0.0 {
        return Incoming(-light.place, light.color, 0.0);
    }
    let offset = light.place - position;
    // Nothing is closer than the surface of the light.
    let closest = max(light.radius * light.radius, 0.0001);
    let distance_squared = max(dot(offset, offset), closest);
    // Falls smoothly to 0 at the end of the range.
    let ratio = distance_squared / (light.range * light.range);
    let window = saturate(1.0 - ratio * ratio);
    let fading = window * window / distance_squared;
    let distance = sqrt(distance_squared);
    return Incoming(offset / max(length(offset), 0.0001), light.color * fading, light.radius / distance);
}
