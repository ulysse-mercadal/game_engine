@group(0) @binding(1) var depth: texture_2d<f32>;

/// The linear color of the lines, and how much they hide.
const LINE: vec4f = vec4f(0.004, 0.004, 0.004, 0.6);

/// The smallest depth of the surfaces at a pixel and beside it. A line covers pixels that are a
/// bit out of its triangles, where the surface that holds it can be closer.
///
/// # Arguments
///
/// * `pixel` - The pixel, from the top left.
fn surface_depth(pixel: vec2i) -> f32 {
    let last = vec2i(textureDimensions(depth)) - 1;
    let steps = array(vec2i(1, 0), vec2i(-1, 0), vec2i(0, 1), vec2i(0, -1));
    var smallest = textureLoad(depth, clamp(pixel, vec2i(0), last), 0).r;
    for (var i = 0; i < 4; i++) {
        let beside = clamp(pixel + steps[i], vec2i(0), last);
        smallest = min(smallest, textureLoad(depth, beside, 0).r);
    }
    return smallest;
}

/// The same color for every line in front of the surfaces. A small margin on the depth keeps those
/// that are on a surface from flickering, see the shader of the mesh that is edited.
@fragment
fn fragment(in: Fragment) -> @location(0) vec4f {
    let own = in.clip.z;
    let moved = select(own + 2e-5, own * 1.002, view.is_perspective > 0.0);
    if moved < surface_depth(vec2i(in.clip.xy)) {
        discard;
    }
    return LINE;
}
