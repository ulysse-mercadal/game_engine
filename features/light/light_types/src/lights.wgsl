struct Light {
    // Position of a point, or direction in which the light goes.
    place: vec3f,
    // 0 for a directional light.
    range: f32,
    color: vec3f,
}

struct Lights {
    count: u32,
    all: array<Light, 64>,
}

@group(0) @binding(1) var<uniform> lights: Lights;

struct Incoming {
    // Towards the light.
    direction: vec3f,
    color: vec3f,
}

fn incoming(light: Light, position: vec3f) -> Incoming {
    if light.range == 0.0 {
        return Incoming(-light.place, light.color);
    }
    let offset = light.place - position;
    let distance_squared = max(dot(offset, offset), 0.0001);
    // Falls smoothly to 0 at the end of the range.
    let ratio = distance_squared / (light.range * light.range);
    let window = saturate(1.0 - ratio * ratio);
    let fading = window * window / distance_squared;
    return Incoming(offset / sqrt(distance_squared), light.color * fading);
}
