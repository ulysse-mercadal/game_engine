/// Bits of the layers that the light reaches.
@group(0) @binding(1) var<uniform> light_layers: u32;

/// Only writes the depth of what the material shows, for the objects that the light reaches.
@fragment
fn fragment(in: Fragment) {
    let point = surface(SurfaceInput(in.position, unit(in.normal), in.uv));
    if !point.visible || (in.layer & light_layers) == 0u {
        discard;
    }
}
