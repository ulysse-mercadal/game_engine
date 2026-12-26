use crate::{GpuMesh, Level, Sphere};
use engine_api::ecs::Resource;
use glam::Vec3;
use render_api::{Lens, Viewpoint};

/// How close to the real shape things are drawn. It is in the settings of the view.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
#[resource(id = "scene.detail")]
pub struct Detail {
    /// How far from its real place a surface can be on the image, in pixels. 0 always shows the whole meshes.
    pub error: f32,
}

impl Default for Detail {
    /// Almost nobody sees the difference.
    fn default() -> Self {
        Self { error: 1.0 }
    }
}

/// How large things are on an image, to know which version of their mesh to show.
#[derive(Clone, Copy, Debug)]
pub struct Sharpness {
    eye: Vec3,
    /// Nothing is seen closer than that.
    nearest: f32,
    /// How large an error can be at a distance of 1, or everywhere if the size of things does not
    /// depend on their distance.
    error: f32,
    /// The height of what is seen, at a distance of 1 in perspective.
    seen: f32,
    is_perspective: bool,
}

impl Sharpness {
    /// What an eye sees.
    ///
    /// # Arguments
    ///
    /// * `eye` - The eye.
    /// * `height` - Of the image, in pixels.
    /// * `detail` - What the user wants.
    pub fn new(eye: &Viewpoint, height: u32, detail: Detail) -> Self {
        let (seen, is_perspective) = match eye.lens {
            Lens::Perspective { field_of_view } => (2.0 * (field_of_view / 2.0).tan(), true),
            Lens::Orthographic { height, .. } => (height, false),
        };
        Self {
            eye: eye.place.translation.into(),
            nearest: eye.near.max(0.0),
            error: detail.error * seen / height.max(1) as f32,
            seen,
            is_perspective,
        }
    }

    /// Which version of a mesh to show: the lightest one that looks the same.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `bounds` - Around the object, in the world.
    pub fn level(&self, mesh: &GpuMesh, bounds: Sphere) -> u8 {
        if self.error <= 0.0 {
            return 0;
        }
        let scale = bounds.radius / mesh.bounds.radius;
        lightest(&mesh.levels, self.largest_error(bounds) / scale)
    }

    /// Whether a shape that is not exactly the one of a mesh looks the same.
    ///
    /// # Arguments
    ///
    /// * `error` - How far it is from the mesh.
    /// * `mesh` - The mesh.
    /// * `bounds` - Around the object, in the world.
    pub fn accepts(&self, error: f32, mesh: &GpuMesh, bounds: Sphere) -> bool {
        let scale = bounds.radius / mesh.bounds.radius;
        error <= 0.0 || error * scale <= self.largest_error(bounds)
    }

    /// The radius of an object, as a part of its distance, or of the height of a plan.
    ///
    /// # Arguments
    ///
    /// * `bounds` - Around the object, in the world.
    pub fn size(&self, bounds: Sphere) -> f32 {
        match self.is_perspective {
            true => bounds.radius / self.eye.distance(bounds.center),
            false => bounds.radius / self.seen,
        }
    }

    /// How far from its real place a surface can be, in the world.
    ///
    /// # Arguments
    ///
    /// * `bounds` - Around the object.
    fn largest_error(&self, bounds: Sphere) -> f32 {
        if !self.is_perspective {
            return self.error;
        }
        let distance = self.eye.distance(bounds.center) - bounds.radius;
        self.error * distance.max(self.nearest)
    }
}

/// The last version that is good enough. The first one always is.
///
/// # Arguments
///
/// * `levels` - The versions, each one further from the mesh than the one before.
/// * `error` - How far from the mesh they can be.
fn lightest(levels: &[Level], error: f32) -> u8 {
    let good = levels
        .iter()
        .skip(1)
        .take_while(|level| level.error <= error);
    good.count() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Affine3A;

    /// How large the error can be for a ball with a radius of 1.
    ///
    /// # Arguments
    ///
    /// * `lens` - How the eye sees. It is at the origin.
    /// * `distance` - Where the center of the ball is.
    fn error(lens: Lens, distance: f32) -> f32 {
        let eye = Viewpoint {
            place: Affine3A::IDENTITY,
            lens,
            near: 0.5,
        };
        let ball = Sphere {
            center: Vec3::NEG_Z * distance,
            radius: 1.0,
        };
        Sharpness::new(&eye, 100, Detail { error: 1.0 }).largest_error(ball)
    }

    #[test]
    fn an_error_is_smaller_from_far_away_only_in_perspective() {
        let field_of_view = std::f32::consts::FRAC_PI_2;
        let perspective = Lens::Perspective { field_of_view };
        assert!((error(perspective, 11.0) - 0.2).abs() < 1e-6);
        assert!((error(perspective, 0.0) - 0.01).abs() < 1e-6);
        let plan = Lens::Orthographic {
            height: 10.0,
            far: 100.0,
        };
        assert_eq!([error(plan, 11.0), error(plan, 50.0)], [0.1; 2]);
    }

    #[test]
    fn the_lightest_good_version_is_shown() {
        let level = |error| Level {
            indices: 0..3,
            error,
        };
        let levels = [0.0, 0.1, 0.4].map(level);
        let chosen = [0.0, 0.1, 0.3, 9.0, f32::NAN].map(|error| lightest(&levels, error));
        assert_eq!(chosen, [0, 1, 1, 2, 0]);
        assert_eq!(lightest(&[], 9.0), 0);
    }
}
