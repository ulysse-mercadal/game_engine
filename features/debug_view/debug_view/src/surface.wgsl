/// How the numbers of a color look on a screen, as light.
///
/// # Arguments
///
/// * `color` - The numbers, from 0 to 1.
fn to_linear(color: vec3f) -> vec3f {
    let low = color / 12.92;
    let high = pow((color + 0.055) / 1.055, vec3f(2.4));
    return select(high, low, color <= vec3f(0.04045));
}

/// What the material says about a pixel.
///
/// # Arguments
///
/// * `in` - What the triangle gives for the pixel.
fn point(in: Fragment) -> SurfaceOutput {
    return surface(SurfaceInput(in.position, unit(in.normal), in.uv));
}

/// The colors of the material, without any light.
@fragment
fn unlit(in: Fragment) -> @location(0) vec4f {
    let point = point(in);
    if !point.visible {
        discard;
    }
    return vec4f(point.color + point.emission, 1.0);
}

/// Red to the right of the world, green to the top, blue to the front.
@fragment
fn normals(in: Fragment, @builtin(front_facing) is_front: bool) -> @location(0) vec4f {
    let point = point(in);
    if !point.visible {
        discard;
    }
    let normal = point.normal * select(-1.0, 1.0, is_front);
    return vec4f(to_linear(normal * 0.5 + 0.5), 1.0);
}

/// In meters. The light is half as strong each time.
const HALF: f32 = 10.0;

/// White close to the eye, black far away. A plan also shows what is behind the eye, in white.
@fragment
fn depth(in: Fragment) -> @location(0) vec4f {
    if !point(in).visible {
        discard;
    }
    let light = exp2(-max(distance_to_eye(view, in.position), 0.0) / HALF);
    return vec4f(to_linear(vec3f(light)), 1.0);
}
