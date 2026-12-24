struct View {
    projection: mat4x4f,
    position: vec3f,
    is_perspective: f32,
    forward: vec3f,
    inverse: mat4x4f,
}

// The direction of the eye from a point.
fn towards_eye(view: View, point: vec3f) -> vec3f {
    if view.is_perspective > 0.0 {
        return normalize(view.position - point);
    }
    return -view.forward;
}

fn distance_to_eye(view: View, point: vec3f) -> f32 {
    if view.is_perspective > 0.0 {
        return distance(view.position, point);
    }
    return dot(point - view.position, view.forward);
}

