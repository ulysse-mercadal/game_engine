const LINE: vec3f = vec3f(0.55);

/// The same color for every line.
@fragment
fn fragment(in: Fragment) -> @location(0) vec4f {
    return vec4f(LINE, 1.0);
}
