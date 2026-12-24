// What a material says about a point of its surface. It knows nothing about lights or
// render modes, each mode calls it in its own way.

struct SurfaceInput {
    position: vec3f,
    // Of the front side, with a length of 1.
    normal: vec3f,
    uv: vec2f,
}

struct SurfaceOutput {
    color: vec3f,
    // Of the front side, with a length of 1.
    normal: vec3f,
    roughness: f32,
    metallic: f32,
    // How much ambient light reaches the point.
    occlusion: f32,
    emission: vec3f,
    // Nothing must be drawn there if false.
    visible: bool,
}

struct Material {
    color: vec3f,
    roughness: f32,
    emission: vec3f,
    metallic: f32,
    opacity: f32,
    cutoff: f32,
    // 0 without an image of normals.
    relief: f32,
    occlusion: f32,
}

@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var color_image: texture_2d<f32>;
@group(1) @binding(2) var color_sampler: sampler;
@group(1) @binding(3) var roughness_metallic_image: texture_2d<f32>;
@group(1) @binding(4) var roughness_metallic_sampler: sampler;
@group(1) @binding(5) var normal_image: texture_2d<f32>;
@group(1) @binding(6) var normal_sampler: sampler;
@group(1) @binding(7) var occlusion_image: texture_2d<f32>;
@group(1) @binding(8) var occlusion_sampler: sampler;
@group(1) @binding(9) var emission_image: texture_2d<f32>;
@group(1) @binding(10) var emission_sampler: sampler;

// Must be called for every pixel, not inside of a condition: images need to know how
// fast the coordinates change from one pixel to the next.
fn surface(in: SurfaceInput) -> SurfaceOutput {
    let color = textureSample(color_image, color_sampler, in.uv);
    let shine = textureSample(roughness_metallic_image, roughness_metallic_sampler, in.uv);
    let direction = textureSample(normal_image, normal_sampler, in.uv).xyz * 2.0 - 1.0;
    let occlusion = textureSample(occlusion_image, occlusion_sampler, in.uv).r;
    let emission = textureSample(emission_image, emission_sampler, in.uv).rgb;
    return SurfaceOutput(
        material.color * color.rgb,
        relief(in, vec3f(direction.xy * material.relief, direction.z)),
        material.roughness * shine.g,
        material.metallic * shine.b,
        mix(1.0, occlusion, material.occlusion),
        material.emission * emission,
        material.opacity * color.a >= material.cutoff,
    );
}

// Turns a direction of the image of normals into one of the world. How the image is
// laid on the surface is found from the neighbor pixels.
fn relief(in: SurfaceInput, direction: vec3f) -> vec3f {
    let position_x = dpdx(in.position);
    let position_y = dpdy(in.position);
    let uv_x = dpdx(in.uv);
    let uv_y = dpdy(in.uv);
    let across_x = cross(position_y, in.normal);
    let across_y = cross(in.normal, position_x);
    // The vertical axis of the screen depends on the graphics API.
    let side = select(-1.0, 1.0, dot(position_x, across_x) > 0.0);
    let right = side * (across_x * uv_x.x + across_y * uv_y.x);
    let bottom = side * (across_x * uv_x.y + across_y * uv_y.y);
    // 0 if the mesh does not say how to lay images.
    let largest = max(dot(right, right), dot(bottom, bottom));
    if largest <= 0.0 {
        return in.normal;
    }
    let slope = (right * direction.x - bottom * direction.y) / sqrt(largest);
    return normalize(slope + in.normal * direction.z);
}
