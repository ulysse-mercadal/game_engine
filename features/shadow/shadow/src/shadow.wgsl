// Bits of the layers that the light reaches.
@group(0) @binding(1) var<uniform> light_layers: u32;

@fragment
fn fragment(in: Fragment) {
    let point = surface(SurfaceInput(in.position, unit(in.normal), in.uv));
    if !point.visible || (in.layer & light_layers) == 0u {
        discard;
    }
}
