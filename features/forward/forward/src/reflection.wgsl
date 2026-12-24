const PI: f32 = 3.14159265;

// Metallic-roughness model of glTF: Lambert for what enters the surface, GGX for what
// bounces on it.
fn reflected(surface: SurfaceOutput, light: vec3f, eye: vec3f) -> vec3f {
    let normal = surface.normal;
    let to_light = dot(normal, light);
    if to_light <= 0.0 {
        return vec3f(0.0);
    }
    let to_eye = max(dot(normal, eye), 0.0001);
    let middle = normalize(light + eye);
    let to_middle = saturate(dot(normal, middle));

    // A perfectly smooth surface would reflect a light as an infinitely small dot.
    let roughness = max(surface.roughness, 0.045);
    let alpha = roughness * roughness;
    let alpha_squared = alpha * alpha;
    let spread = to_middle * to_middle * (alpha_squared - 1.0) + 1.0;
    let distribution = alpha_squared / (PI * spread * spread);
    let shadowing = 0.5 / (
        to_light * sqrt(to_eye * to_eye * (1.0 - alpha_squared) + alpha_squared) +
        to_eye * sqrt(to_light * to_light * (1.0 - alpha_squared) + alpha_squared)
    );
    let facing = mix(vec3f(0.04), surface.color, surface.metallic);
    let fresnel = facing + (1.0 - facing) * pow(1.0 - saturate(dot(eye, middle)), 5.0);

    let diffuse = (1.0 - fresnel) * (1.0 - surface.metallic) * surface.color / PI;
    return (diffuse + fresnel * distribution * shadowing) * to_light;
}
