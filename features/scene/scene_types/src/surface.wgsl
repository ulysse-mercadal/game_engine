// What a material says about a point of its surface. It knows nothing about lights or
// render modes, each mode calls it in its own way.

struct SurfaceInput {
    position: vec3f,
    normal: vec3f,
    uv: vec2f,
}

struct SurfaceOutput {
    color: vec3f,
    normal: vec3f,
    roughness: f32,
    metallic: f32,
    emission: vec3f,
}

struct Material {
    color: vec3f,
    roughness: f32,
    emission: vec3f,
    metallic: f32,
}

@group(1) @binding(0) var<uniform> material: Material;

fn surface(in: SurfaceInput) -> SurfaceOutput {
    return SurfaceOutput(
        material.color,
        in.normal,
        material.roughness,
        material.metallic,
        material.emission,
    );
}
