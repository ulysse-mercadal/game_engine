/// Only writes the depth of what the material shows.
@fragment
fn fragment(in: Fragment) {
    if !surface(SurfaceInput(in.position, unit(in.normal), in.uv, in.color)).visible {
        discard;
    }
}
