struct StudioLight {
    /// Towards the light, with a length of 1.
    direction: vec3f,
    color: vec3f,
}

struct Studio {
    /// The light from the top, and from the bottom.
    sky: vec3f,
    ground: vec3f,
    /// The color of every surface, if its last number is 1.
    clay: vec4f,
    lights: array<StudioLight, 4>,
    /// 1 if the directions of the lights are those of the eye: right, up, then towards it.
    follows_eye: f32,
}

@group(0) @binding(1) var<uniform> studio: Studio;

/// Below this light, a color of the image is the one of the surface. Above, it gets closer and closer
/// to white.
const SHOULDER: f32 = 0.8;

/// A point of the world that is seen at a place of the image.
///
/// # Arguments
///
/// * `place` - The place, from -1 to 1.
fn seen_at(place: vec2f) -> vec3f {
    let point = view.inverse * vec4f(place, 0.5, 1.0);
    return point.xyz / point.w;
}

/// Turns a direction of the studio into one of the world.
///
/// # Arguments
///
/// * `direction` - The direction of a light.
fn in_world(direction: vec3f) -> vec3f {
    let middle = seen_at(vec2f(0.0));
    let right = normalize(seen_at(vec2f(1.0, 0.0)) - middle);
    let up = normalize(seen_at(vec2f(0.0, 1.0)) - middle);
    let turned = right * direction.x + up * direction.y - view.forward * direction.z;
    return select(direction, turned, studio.follows_eye > 0.0);
}

/// The light that comes from everywhere around, in one direction.
///
/// # Arguments
///
/// * `direction` - Where it comes from, with a length of 1.
fn around(direction: vec3f) -> vec3f {
    return mix(studio.ground, studio.sky, direction.y * 0.5 + 0.5);
}

/// How much of the light around bounces on a surface, with the fit of Karis for GGX.
///
/// # Arguments
///
/// * `facing` - What bounces when the eye is in front.
/// * `roughness` - The roughness of the surface.
/// * `to_eye` - Cosine of the angle between the normal and the eye.
fn bounced(facing: vec3f, roughness: f32, to_eye: f32) -> vec3f {
    let part = roughness * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let edge = min(part.x * part.x, exp2(-9.28 * to_eye)) * part.x + part.y;
    let scale = vec2f(-1.04, 1.04) * edge + part.zw;
    return facing * scale.x + scale.y;
}

/// How bright a light is on a surface that is smooth enough to show it, for a light of 1.
///
/// # Arguments
///
/// * `normal` - Of the surface, with a length of 1.
/// * `light` - Towards the light, with a length of 1.
/// * `eye` - Towards the eye, with a length of 1.
/// * `roughness` - The roughness of the surface.
fn shine(normal: vec3f, light: vec3f, eye: vec3f, roughness: f32) -> f32 {
    let middle = normalize(light + eye);
    let to_middle = saturate(dot(normal, middle));
    let alpha = max(roughness * roughness, 0.01);
    let spread = to_middle * to_middle * (alpha * alpha - 1.0) + 1.0;
    let to_light = saturate(dot(light, middle));
    let visible = max(to_light * to_light, 0.1) * (roughness + 0.5);
    return alpha * alpha / (4.0 * spread * spread * visible);
}

/// Brings any light into what a screen can show.
///
/// # Arguments
///
/// * `color` - The light.
fn shown(color: vec3f) -> vec3f {
    let room = 1.0 - SHOULDER;
    let above = SHOULDER + room * (1.0 - exp(-(color - SHOULDER) / room));
    return select(above, color, color <= vec3f(SHOULDER));
}

/// The surface in the light of the studio, whatever the lights of the scene.
@fragment
fn fragment(in: Fragment, @builtin(front_facing) is_front: bool) -> @location(0) vec4f {
    var point = surface(SurfaceInput(in.position, unit(in.normal), in.uv, in.color));
    if !point.visible {
        discard;
    }
    if studio.clay.a > 0.0 {
        point = SurfaceOutput(
            studio.clay.rgb * in.color, unit(in.normal), 1.0, 0.0, 1.0, vec3f(0.0), 1.0, true,
        );
    }
    let normal = point.normal * select(-1.0, 1.0, is_front);
    let eye = towards_eye(view, in.position);
    let facing = mix(vec3f(0.04), point.color, point.metallic);
    let diffuse = point.color * (1.0 - point.metallic);
    let mirror = around(reflect(-eye, normal));
    let to_eye = saturate(dot(normal, eye));
    var color = diffuse * around(normal) + mirror * bounced(facing, point.roughness, to_eye);
    color *= point.occlusion;
    for (var i = 0; i < 4; i++) {
        let direction = in_world(studio.lights[i].direction);
        let received = studio.lights[i].color * saturate(dot(normal, direction));
        color += received * (diffuse + facing * shine(normal, direction, eye, point.roughness));
    }
    return vec4f(shown(color + point.emission), point.opacity);
}
