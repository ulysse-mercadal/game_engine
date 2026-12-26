struct SurfaceInput {
    position: vec3f,
    /// Of the front side, with a length of 1.
    normal: vec3f,
    uv: vec2f,
    /// The one of the mesh, as light. It multiplies the one of the material.
    color: vec3f,
}

struct SurfaceOutput {
    color: vec3f,
    /// Of the front side, with a length of 1.
    normal: vec3f,
    roughness: f32,
    metallic: f32,
    /// How much ambient light reaches the point.
    occlusion: f32,
    emission: vec3f,
    /// How much it hides what is behind. 1 unless the material is blended.
    opacity: f32,
    /// Nothing must be drawn there if false.
    visible: bool,
}

struct Material {
    color: vec3f,
    roughness: f32,
    emission: vec3f,
    metallic: f32,
    opacity: f32,
    /// Nothing is drawn where the opacity is lower. Negative if what is behind shows through.
    cutoff: f32,
    /// 0 without an image of normals.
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

/// The square of how much a normal at least goes out of the surface, for it to always have a direction.
const LEAST_HEIGHT: f32 = 1e-4;

/// What the material says about a point of its surface. It knows nothing about lights or render
/// modes, each mode calls it in its own way.
///
/// Must be called for every pixel, not inside of a condition: images need to know how fast the
/// coordinates change from one pixel to the next.
///
/// # Arguments
///
/// * `in` - The point.
fn surface(in: SurfaceInput) -> SurfaceOutput {
    let color = textureSample(color_image, color_sampler, in.uv);
    let shine = textureSample(roughness_metallic_image, roughness_metallic_sampler, in.uv);
    let slope = textureSample(normal_image, normal_sampler, in.uv).xy * 2.0 - 1.0;
    let height = sqrt(max(1.0 - dot(slope, slope), LEAST_HEIGHT));
    let occlusion = textureSample(occlusion_image, occlusion_sampler, in.uv).r;
    let emission = textureSample(emission_image, emission_sampler, in.uv).rgb;
    let opacity = material.opacity * color.a;
    return SurfaceOutput(
        material.color * color.rgb * in.color,
        relief(in, vec3f(slope * material.relief, height)),
        material.roughness * shine.g,
        material.metallic * shine.b,
        mix(1.0, occlusion, material.occlusion),
        material.emission * emission,
        select(1.0, saturate(opacity), material.cutoff < 0.0),
        opacity >= material.cutoff,
    );
}

/// Turns a direction of the image of normals into one of the world. How the image is laid on
/// the surface is found from the neighbor pixels, whose order from top to bottom depends on the
/// graphics API. Without coordinates for the images, the normal of the surface stays.
///
/// # Arguments
///
/// * `in` - The point.
/// * `direction` - The one of the image, with the relief of the material.
fn relief(in: SurfaceInput, direction: vec3f) -> vec3f {
    let position_x = dpdx(in.position);
    let position_y = dpdy(in.position);
    let uv_x = dpdx(in.uv);
    let uv_y = dpdy(in.uv);
    let across_x = cross(position_y, in.normal);
    let across_y = cross(in.normal, position_x);
    let side = select(-1.0, 1.0, dot(position_x, across_x) > 0.0);
    let right = side * (across_x * uv_x.x + across_y * uv_y.x);
    let bottom = side * (across_x * uv_x.y + across_y * uv_y.y);
    let largest = max(dot(right, right), dot(bottom, bottom));
    if largest <= 0.0 {
        return in.normal;
    }
    let slope = (right * direction.x - bottom * direction.y) / sqrt(largest);
    return normalize(slope + in.normal * direction.z);
}
