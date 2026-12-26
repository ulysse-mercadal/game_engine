struct Pass {
    ambient: vec3f,
}

@group(0) @binding(2) var<uniform> settings: Pass;

/// The light that the surface sends to the eye, and how much it hides what is behind.
///
/// Masks and shadows are slow to read, so they are left out where no light would come. Shadows
/// do not follow the relief of the material. Values above 65504 do not fit in the
/// image.
@fragment
fn fragment(in: Fragment, @builtin(front_facing) is_front: bool) -> @location(0) vec4f {
    let width = max(length(dpdx(in.position)), length(dpdy(in.position)));
    var point = surface(SurfaceInput(in.position, unit(in.normal), in.uv, in.color));
    if !point.visible {
        discard;
    }
    let front = select(-1.0, 1.0, is_front);
    point.normal *= front;
    let side = front * unit(in.normal);
    let eye = towards_eye(view, in.position);
    var color = point.emission + settings.ambient * point.color * point.occlusion;
    let around = lights_around(in.position);
    for (var i = 0u; i < around.count; i++) {
        let light = light_around(around, i);
        if (light.layers & in.layer) == 0u {
            continue;
        }
        let ray = incoming(light, in.position);
        if all(ray.color <= vec3f(0.0)) {
            continue;
        }
        var received = ray.color * reflected(point, ray, eye);
        if any(received > vec3f(0.0)) {
            received *= through_mask(light, in.position, width);
        }
        if any(received > vec3f(0.0)) {
            color += received * lit_part(light, in.position, side);
        }
    }
    return vec4f(min(color, vec3f(65504.0)), point.opacity);
}
