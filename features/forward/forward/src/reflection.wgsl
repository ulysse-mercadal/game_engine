const PI: f32 = 3.14159265;

/// The part of a light that goes to the eye, with the metallic-roughness model of glTF: Lambert
/// for what enters the surface, GGX for what bounces on it.
///
/// The roughness is never 0, because a perfectly smooth surface would reflect a light as an
/// infinitely small dot. The reflection of a large light is larger, but not brighter as a
/// whole.
///
/// # Arguments
///
/// * `surface` - What the material says about the point.
/// * `light` - The light that comes there.
/// * `eye` - Direction of the eye, with a length of 1.
fn reflected(surface: SurfaceOutput, light: Incoming, eye: vec3f) -> vec3f {
    let normal = surface.normal;
    let to_light = dot(normal, light.direction);
    if to_light <= 0.0 {
        return vec3f(0.0);
    }
    let to_eye = max(dot(normal, eye), 0.0001);
    let middle = normalize(brightest(light, reflect(-eye, normal)) + eye);
    let to_middle = saturate(dot(normal, middle));

    let roughness = max(surface.roughness, 0.045);
    let alpha = roughness * roughness;
    let alpha_squared = alpha * alpha;
    let spread = to_middle * to_middle * (alpha_squared - 1.0) + 1.0;
    let widened = saturate(alpha + 0.5 * light.size);
    let dimming = alpha * alpha / (widened * widened);
    let distribution = dimming * alpha_squared / (PI * spread * spread);
    let shadowing = 0.5 / (
        to_light * sqrt(to_eye * to_eye * (1.0 - alpha_squared) + alpha_squared) +
        to_eye * sqrt(to_light * to_light * (1.0 - alpha_squared) + alpha_squared)
    );
    let facing = mix(vec3f(0.04), surface.color, surface.metallic);
    let fresnel = facing + (1.0 - facing) * pow(1.0 - saturate(dot(eye, middle)), 5.0);

    let diffuse = (1.0 - fresnel) * (1.0 - surface.metallic) * surface.color / PI;
    return (diffuse + fresnel * distribution * shadowing) * to_light;
}

/// Towards the part of the light that the surface reflects the most: the closest one to the
/// direction where the eye would see it in a mirror.
///
/// # Arguments
///
/// * `light` - The light.
/// * `mirror` - This direction, with a length of 1.
fn brightest(light: Incoming, mirror: vec3f) -> vec3f {
    let gap = dot(light.direction, mirror) * mirror - light.direction;
    let part = saturate(light.size / max(length(gap), 0.0001));
    return normalize(light.direction + gap * part);
}
