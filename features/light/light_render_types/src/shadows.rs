use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4, Vec4Swizzles};

/// How many shadow maps a frame can have. The sun takes one for each of its
/// [`CASCADES`], a point light one for each of its 6 sides. `shadows.wgsl` has the same.
pub const MAX_SHADOW_MAPS: usize = 40;

/// How many maps share the shadows of a sun, from the closest to the furthest.
pub const CASCADES: usize = 4;

/// WGSL of `lit_part()`, which tells how much of a light reaches a point. It comes after
/// [`LIGHTS_SHADER`](crate::LIGHTS_SHADER), and reads a texture with all the maps in the
/// group 0, binding 3, with a sampler that compares, binding 4.
pub const SHADOWS_SHADER: &str = include_str!("shadows.wgsl");

/// The texture that holds every map is this many times wider than high.
pub const SHADOWS_RATIO: u32 = 2;

/// What a light sees in one direction, to know what it does not reach.
#[derive(Clone, Debug)]
pub struct ShadowMap {
    /// From the world to the map. The depth goes from 1, near, to 0, far away.
    pub projection: Mat4,
    /// Left, top, width and height in the texture that holds every map, whose sides are 1.
    pub area: Vec4,
    /// Bits of the layers that the light reaches.
    pub layers: u32,
    /// Around what the light reaches. `None` for a sun.
    pub reach: Option<(Vec3, f32)>,
}

impl ShadowMap {
    /// Whether a sphere may have a shadow in this map.
    ///
    /// # Arguments
    ///
    /// * `center` - Center of the sphere.
    /// * `radius` - Radius of the sphere.
    pub fn sees(&self, center: Vec3, radius: f32) -> bool {
        let is_reached = |(light, range): (Vec3, f32)| light.distance(center) < range + radius;
        self.reach.is_none_or(is_reached) && self.is_between_sides(center, radius)
    }

    /// Whether a part of a sphere is between the four sides of the map.
    ///
    /// # Arguments
    ///
    /// * `center` - Center of the sphere.
    /// * `radius` - Radius of the sphere.
    fn is_between_sides(&self, center: Vec3, radius: f32) -> bool {
        let rows = self.projection.transpose();
        let sides = [rows.x_axis, -rows.x_axis, rows.y_axis, -rows.y_axis];
        sides.into_iter().all(|side| {
            let plane = rows.w_axis + side;
            plane.dot(center.extend(1.0)) >= -radius * plane.xyz().length()
        })
    }
}

/// The same for shaders.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ShadowUniform {
    pub projection: [[f32; 4]; 4],
    pub area: [f32; 4],
    /// Of what the map covers in the world. At a distance of 1 for a point light.
    pub width: f32,
    pub softness: f32,
    pub padding: [f32; 2],
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Affine3A;
    use render_api::{Lens, Viewpoint};

    #[test]
    fn a_map_only_sees_what_is_in_front_and_close_enough() {
        let eye = Viewpoint {
            place: Affine3A::IDENTITY,
            lens: Lens::Perspective {
                field_of_view: 90_f32.to_radians(),
            },
            near: 0.1,
        };
        let map = ShadowMap {
            projection: eye.projection(1.0),
            area: Vec4::ZERO,
            layers: 1,
            reach: Some((Vec3::ZERO, 10.0)),
        };
        assert!(map.sees(Vec3::NEG_Z * 5.0, 0.5));
        assert!(map.sees(Vec3::NEG_Z * 10.4, 0.5));
        assert!(!map.sees(Vec3::NEG_Z * 10.6, 0.5));
        assert!(!map.sees(Vec3::Z * 5.0, 0.5));
        assert!(map.sees(Vec3::new(5.5, 0.0, -5.0), 0.5));
        assert!(!map.sees(Vec3::new(6.0, 0.0, -5.0), 0.5));
    }
}
