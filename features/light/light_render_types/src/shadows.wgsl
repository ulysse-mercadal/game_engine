struct Shadow {
    projection: mat4x4f,
    // Left, top, width and height in the texture.
    area: vec4f,
    // Of what the map covers in the world, at a distance of 1 for a point light.
    width: f32,
    softness: f32,
}

@group(0) @binding(3) var shadow_maps: texture_depth_2d;
@group(0) @binding(4) var shadow_sampler: sampler_comparison;

// A map of the sun leaves its edge to the next one, which is larger.
const INSIDE: f32 = 0.95;
// Of the blur, in pixels of the map.
const SHARP: f32 = 1.0;
const SOFT: f32 = 5.0;

// How much of a light reaches a point, from 0 to 1. The normal has a length of 1.
fn lit_part(light: Light, position: vec3f, normal: vec3f) -> f32 {
    if light.map_count == 0u {
        return 1.0;
    }
    if light.range > 0.0 {
        let offset = position - light.place;
        let size = abs(offset);
        let distance = max(size.x, max(size.y, size.z));
        let map = light.first_map + side_of_cube(offset, size, distance);
        return lit_in_map(map, position, normal, distance);
    }
    for (var i = 0u; i < light.map_count; i++) {
        let map = light.first_map + i;
        let place = lights.shadows[map].projection * vec4f(position, 1.0);
        // What is further than a map can still be in the next one.
        if max(abs(place.x), abs(place.y)) < INSIDE && place.z > 0.0 {
            return lit_in_map(map, position, normal, 1.0);
        }
    }
    return 1.0;
}

// In the order +X, -X, +Y, -Y, +Z, -Z.
fn side_of_cube(offset: vec3f, size: vec3f, largest: f32) -> u32 {
    if size.x == largest {
        return select(1u, 0u, offset.x > 0.0);
    }
    if size.y == largest {
        return select(3u, 2u, offset.y > 0.0);
    }
    return select(5u, 4u, offset.z > 0.0);
}

fn lit_in_map(index: u32, position: vec3f, normal: vec3f, distance: f32) -> f32 {
    let shadow = lights.shadows[index];
    let pixel = 1.0 / vec2f(textureDimensions(shadow_maps));
    let blur = mix(SHARP, SOFT, shadow.softness);
    // A surface would be in its own shadow: a pixel of the map covers points that are a
    // little closer to the light. The blur looks even further.
    let covered = shadow.width * distance * pixel.x / shadow.area.z;
    let above = position + normal * covered * (1.0 + blur);
    let clip = shadow.projection * vec4f(above, 1.0);
    let place = clip.xyz / clip.w;
    let center = shadow.area.xy + (place.xy * vec2f(0.5, -0.5) + 0.5) * shadow.area.zw;
    let lowest = shadow.area.xy + pixel * 0.5;
    let highest = shadow.area.xy + shadow.area.zw - pixel * 0.5;
    var lit = 0.0;
    for (var y = -1.5; y < 2.0; y += 1.0) {
        for (var x = -1.5; x < 2.0; x += 1.0) {
            let at = clamp(center + vec2f(x, y) * pixel * blur / 1.5, lowest, highest);
            lit += textureSampleCompareLevel(shadow_maps, shadow_sampler, at, place.z);
        }
    }
    return lit / 16.0;
}
