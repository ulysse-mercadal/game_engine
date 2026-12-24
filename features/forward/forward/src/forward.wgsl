struct Pass {
    ambient: vec3f,
}

@group(0) @binding(2) var<uniform> settings: Pass;

@fragment
fn fragment(in: Fragment, @builtin(front_facing) is_front: bool) -> @location(0) vec4f {
    var point = surface(SurfaceInput(in.position, unit(in.normal), in.uv));
    if !point.visible {
        discard;
    }
    let front = select(-1.0, 1.0, is_front);
    point.normal *= front;
    // Without the relief of the material.
    let side = front * unit(in.normal);
    let eye = towards_eye(view, in.position);
    var color = point.emission + settings.ambient * point.color * point.occlusion;
    for (var i = 0u; i < lights.count; i++) {
        if (lights.all[i].layers & in.layer) == 0u {
            continue;
        }
        let light = incoming(lights.all[i], in.position);
        let part = lit_part(lights.all[i], in.position, side);
        color += part * light.color * reflected(point, light, eye);
    }
    // Greater values do not fit in the image.
    return vec4f(min(color, vec3f(65504.0)), 1.0);
}
