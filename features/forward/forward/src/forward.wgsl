struct Pass {
    ambient: vec3f,
}

@group(0) @binding(2) var<uniform> settings: Pass;

@fragment
fn fragment(in: Fragment, @builtin(front_facing) is_front: bool) -> @location(0) vec4f {
    let width = max(length(dpdx(in.position)), length(dpdy(in.position)));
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
        var received = light.color * reflected(point, light, eye);
        // Masks and shadows are slow to read.
        if any(received > vec3f(0.0)) {
            received *= through_mask(lights.all[i], in.position, width);
        }
        if any(received > vec3f(0.0)) {
            color += received * lit_part(lights.all[i], in.position, side);
        }
    }
    // Greater values do not fit in the image.
    return vec4f(min(color, vec3f(65504.0)), 1.0);
}
