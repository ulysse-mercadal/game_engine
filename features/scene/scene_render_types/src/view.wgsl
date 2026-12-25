struct View {
    projection: mat4x4f,
    position: vec3f,
    is_perspective: f32,
    forward: vec3f,
    inverse: mat4x4f,
}

/// The direction of the eye from a point, with a length of 1.
///
/// # Arguments
///
/// * `view` - What the image is seen from.
/// * `point` - The point, in the world.
fn towards_eye(view: View, point: vec3f) -> vec3f {
    if view.is_perspective > 0.0 {
        return normalize(view.position - point);
    }
    return -view.forward;
}

/// How far a point is from the eye, in meters. For a plan, it is negative behind the eye.
///
/// # Arguments
///
/// * `view` - What the image is seen from.
/// * `point` - The point, in the world.
fn distance_to_eye(view: View, point: vec3f) -> f32 {
    if view.is_perspective > 0.0 {
        return distance(view.position, point);
    }
    return dot(point - view.position, view.forward);
}
