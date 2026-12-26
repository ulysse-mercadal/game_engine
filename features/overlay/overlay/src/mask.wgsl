/// Marks the pixels that the material shows.
@fragment
fn fragment(in: Fragment) -> @location(0) vec4f {
    if !surface(SurfaceInput(in.position, unit(in.normal), in.uv, in.color)).visible {
        discard;
    }
    return vec4f(1.0);
}
