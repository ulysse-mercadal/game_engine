//! What an eye may see.

use crate::Sphere;
use glam::{Mat4, Vec4, Vec4Swizzles};
use render_api::Viewpoint;
use std::ops::Range;

/// Objects out of sight that are drawn anyway between two that are seen: they cost less than
/// another call.
const LARGEST_GAP: u32 = 16;

/// The volume that an image shows.
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    /// Points on the good side of a plane give a positive number, their distance to it.
    planes: [Vec4; 6],
}

impl Frustum {
    /// What an eye sees.
    ///
    /// # Arguments
    ///
    /// * `viewpoint` - The eye.
    /// * `ratio` - The width of the image over its height.
    pub fn new(viewpoint: &Viewpoint, ratio: f32) -> Self {
        Self::of(viewpoint.projection(ratio))
    }

    /// What a projection shows.
    ///
    /// The last plane has no direction if there is no limit to how far the eye sees.
    ///
    /// # Arguments
    ///
    /// * `projection` - From the world to the image, where the depth goes from 1 to 0.
    fn of(projection: Mat4) -> Self {
        let rows = projection.transpose();
        let planes = [
            rows.w_axis + rows.x_axis,
            rows.w_axis - rows.x_axis,
            rows.w_axis + rows.y_axis,
            rows.w_axis - rows.y_axis,
            rows.w_axis - rows.z_axis,
            rows.z_axis,
        ];
        Self {
            planes: planes.map(|plane| match plane.xyz().length() {
                0.0 => Vec4::ZERO,
                length => plane / length,
            }),
        }
    }

    /// Whether a part of a sphere may be seen.
    ///
    /// A place that is not a number is not known to be out of sight, so it counts as
    /// seen.
    ///
    /// # Arguments
    ///
    /// * `sphere` - In the world.
    pub fn sees(&self, sphere: Sphere) -> bool {
        let center = sphere.center.extend(1.0);
        let is_out = |plane: &Vec4| plane.dot(center) < -sphere.radius;
        !self.planes.iter().any(is_out)
    }

    /// The instances to draw, in as few ranges as is useful, with how many of them are seen.
    ///
    /// # Arguments
    ///
    /// * `bounds` - Around every instance.
    /// * `instances` - Those to choose from.
    pub fn visible(&self, bounds: &[Sphere], instances: Range<u32>) -> (Vec<Range<u32>>, usize) {
        join(instances.filter(|index| self.sees(bounds[*index as usize])))
    }
}

/// Puts instances in as few ranges as is useful. Gives how many there are too.
///
/// # Arguments
///
/// * `instances` - The instances, in order.
pub fn join(instances: impl Iterator<Item = u32>) -> (Vec<Range<u32>>, usize) {
    let mut ranges: Vec<Range<u32>> = Vec::new();
    let mut count = 0;
    for index in instances {
        count += 1;
        let last = ranges.last_mut();
        match last.filter(|range| index - range.end <= LARGEST_GAP) {
            Some(range) => range.end = index + 1,
            None => ranges.push(index..index + 1),
        }
    }
    (ranges, count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Affine3A, Vec3};
    use render_api::Lens;

    /// An eye at the origin, which looks towards -Z.
    ///
    /// # Arguments
    ///
    /// * `lens` - How it sees.
    fn eye(lens: Lens) -> Frustum {
        let viewpoint = Viewpoint {
            place: Affine3A::IDENTITY,
            lens,
            near: 1.0,
        };
        Frustum::new(&viewpoint, 1.0)
    }

    /// Around an object.
    ///
    /// # Arguments
    ///
    /// * `center` - In the world.
    /// * `radius` - Its size.
    fn sphere(center: [f32; 3], radius: f32) -> Sphere {
        let center = Vec3::from(center);
        Sphere { center, radius }
    }

    #[test]
    fn only_what_is_in_the_image_is_seen() {
        let right_angle = std::f32::consts::FRAC_PI_2;
        let perspective = eye(Lens::Perspective {
            field_of_view: right_angle,
        });
        let plan = eye(Lens::Orthographic {
            height: 4.0,
            far: 20.0,
        });
        for (center, radius, in_perspective, in_plan) in [
            ([0.0, 0.0, -5.0], 1.0, true, true),
            ([0.0, 0.0, 5.0], 1.0, false, false),
            ([0.0, 0.0, 5.0], 7.0, true, true),
            ([4.9, 0.0, -5.0], 0.1, true, false),
            ([5.2, 0.0, -5.0], 0.1, false, false),
            ([5.2, 0.0, -5.0], 0.2, true, false),
            ([0.0, 0.0, -1e6], 1.0, true, false),
            ([f32::NAN; 3], 1.0, true, true),
        ] {
            let sphere = sphere(center, radius);
            assert_eq!(perspective.sees(sphere), in_perspective, "{sphere:?}");
            assert_eq!(plan.sees(sphere), in_plan, "{sphere:?}");
        }
    }

    #[test]
    fn small_gaps_do_not_split_what_is_drawn() {
        let frustum = eye(Lens::Orthographic {
            height: 4.0,
            far: 20.0,
        });
        let seen = [2, 3, 10, 40, 41];
        let bounds: Vec<_> = (0..50)
            .map(|index| match seen.contains(&index) {
                true => sphere([0.0, 0.0, -5.0], 1.0),
                false => sphere([0.0, 0.0, 5.0], 1.0),
            })
            .collect();
        let visible = frustum.visible(&bounds, 0..50);
        assert_eq!(visible, (vec![2..11, 40..42], 5));
        assert_eq!(frustum.visible(&bounds, 11..40), (vec![], 0));
    }
}
