@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var depth: texture_2d<f32>;

/// Place in the image of a point of an object.
///
/// # Arguments
///
/// * `position` - The point.
/// * `row_x` - The first row of the matrix that places the object.
/// * `row_y` - Its second row.
/// * `row_z` - Its third row.
fn clip_of(position: vec3f, row_x: vec4f, row_y: vec4f, row_z: vec4f) -> vec4f {
    let local = vec4f(position, 1.0);
    let place = vec3f(dot(row_x, local), dot(row_y, local), dot(row_z, local));
    return view.projection * vec4f(place, 1.0);
}

/// Whether something else is in front of a surface that is drawn again.
///
/// A small margin on the depth keeps the surface from hiding itself. It is added in a plan, where
/// the depth changes by the same amount for each meter, and multiplied with perspective, where it
/// does not.
///
/// # Arguments
///
/// * `clip` - The place of the surface in the image.
fn is_behind(clip: vec4f) -> bool {
    let surface = textureLoad(depth, vec2i(clip.xy), 0).r;
    let moved = select(clip.z + 2e-6, clip.z * 1.0002, view.is_perspective > 0.0);
    return moved < surface;
}
