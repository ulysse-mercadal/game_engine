use editor_api::egui::{Pos2, Vec2, vec2};
use glam::{Affine3A, Mat3, Quat, Vec3};
use scene_editor_types::{Projection, Ray};

/// Handles that are almost seen from the side, or straight ahead, would send objects very
/// far for a small move. As the sine of an angle.
const FLATTEST: f32 = 0.05;

/// Length of the arrows, and radius of the ring around everything, in points of the
/// screen.
pub(crate) const LENGTH: f32 = 111.0;

/// What a handle does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GizmoKind {
    Move,
    Turn,
    Scale,
}

/// Where the handles are in the world. They keep the same size on the screen.
#[derive(Clone, Copy, Debug)]
pub struct Gizmo {
    pub center: Vec3,
    /// Of length 1.
    pub axes: Mat3,
    /// Towards the user.
    pub towards_eye: Vec3,
    /// The length in the world of one point of the screen.
    pub unit: f32,
}

/// A part that can be held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Axis(usize),
    /// The plane that is perpendicular to an axis.
    Plane(usize),
    /// Around the direction of the eye, or along every axis.
    All,
}

impl Gizmo {
    /// The gizmo of an object. `None` behind the eye.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the object is.
    /// * `is_local` - Whether the axes are those of the object, and not of the world.
    /// * `projection` - Where things are on the screen.
    pub fn on(place: &Affine3A, is_local: bool, projection: &Projection) -> Option<Self> {
        let axes = match is_local {
            true => Mat3::from_quat(turn_of(place)),
            false => Mat3::IDENTITY,
        };
        Self::new(place.translation.into(), axes, projection)
    }

    /// The gizmo of a place. `None` behind the eye.
    ///
    /// # Arguments
    ///
    /// * `center` - The place.
    /// * `axes` - The axes of the handles, of length 1.
    /// * `projection` - Where things are on the screen.
    pub fn new(center: Vec3, axes: Mat3, projection: &Projection) -> Option<Self> {
        let ray = projection.ray(projection.point(center)?);
        Some(Self {
            center,
            axes,
            towards_eye: -ray.direction.normalize(),
            unit: projection.length_at(center)?,
        })
    }

    /// The point of the world at some place along the axes, in points of the screen.
    ///
    /// # Arguments
    ///
    /// * `place` - The place, along each axis.
    pub fn at(&self, place: Vec3) -> Vec3 {
        self.center + self.axes * place * self.unit
    }

    /// The axis to turn around.
    ///
    /// # Arguments
    ///
    /// * `handle` - The handle.
    pub fn around(&self, handle: Handle) -> Vec3 {
        match handle {
            Handle::Axis(axis) | Handle::Plane(axis) => self.axes.col(axis),
            Handle::All => self.towards_eye,
        }
    }

    /// Where the mouse holds an axis or a plane, in meters along each axis. `None` if they
    /// go straight to the eye.
    ///
    /// # Arguments
    ///
    /// * `handle` - The handle.
    /// * `ray` - What the mouse points to.
    pub fn held(&self, handle: Handle, ray: Ray) -> Option<Vec3> {
        match handle {
            Handle::Axis(axis) => {
                let mut held = Vec3::ZERO;
                held[axis] = along(self.center, self.axes.col(axis), ray)?;
                Some(held)
            }
            Handle::Plane(axis) => {
                let normal = self.axes.col(axis);
                let slope = ray.direction.dot(normal);
                let distance = (self.center - ray.origin).dot(normal) / slope;
                let is_flat = slope.abs() < FLATTEST * ray.direction.length();
                let is_seen = !is_flat && distance > ray.start;
                let hit = ray.origin + ray.direction * distance;
                let mut held = self.axes.transpose() * (hit - self.center);
                held[axis] = 0.0;
                is_seen.then_some(held)
            }
            Handle::All => None,
        }
    }
}

/// How an object is turned, without its scale, even if it is flat.
///
/// # Arguments
///
/// * `place` - Where the object is.
pub fn turn_of(place: &Affine3A) -> Quat {
    let (_, rotation, _) = place.to_scale_rotation_translation();
    match rotation.is_finite() {
        true => rotation.normalize(),
        false => Quat::IDENTITY,
    }
}

/// How far along a line is its closest point to a ray. `None` behind the eye.
///
/// # Arguments
///
/// * `start` - A point of the line.
/// * `axis` - The direction of the line, with a length of 1.
/// * `ray` - What the mouse points to.
fn along(start: Vec3, axis: Vec3, ray: Ray) -> Option<f32> {
    let direction = ray.direction.normalize();
    let cosine = axis.dot(direction);
    let sine_squared = 1.0 - cosine * cosine;
    if sine_squared < FLATTEST * FLATTEST {
        return None;
    }
    let from_eye = start - ray.origin;
    let distance = (cosine * direction.dot(from_eye) - axis.dot(from_eye)) / sine_squared;
    let depth = (from_eye + axis * distance).dot(direction);
    let is_ahead = depth > ray.start * ray.direction.length();
    is_ahead.then_some(distance)
}

/// Closest point of a line to another point, both on the screen.
///
/// # Arguments
///
/// * `point` - The other point.
/// * `start` - The start of the line.
/// * `end` - Its end.
pub fn closest_on_line(point: Pos2, [start, end]: [Pos2; 2]) -> Pos2 {
    let line = end - start;
    let length = line.length_sq();
    if length == 0.0 {
        return start;
    }
    start + line * ((point - start).dot(line) / length).clamp(0.0, 1.0)
}

/// Turns a direction by a quarter turn on the screen.
///
/// # Arguments
///
/// * `vector` - The direction.
pub fn perpendicular(vector: Vec2) -> Vec2 {
    vec2(-vector.y, vector.x)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIZMO: Gizmo = Gizmo {
        center: Vec3::ZERO,
        axes: Mat3::IDENTITY,
        towards_eye: Vec3::Z,
        unit: 0.01,
    };

    /// The ray to a point, from an eye in front of the center and a bit above.
    ///
    /// # Arguments
    ///
    /// * `point` - The point that it looks at.
    fn towards(point: Vec3) -> Ray {
        let origin = Vec3::new(0.0, 1.0, 5.0);
        Ray {
            origin,
            direction: point - origin,
            start: 0.0,
        }
    }

    #[test]
    fn a_handle_is_held_under_the_mouse() {
        let held = |handle, point| GIZMO.held(handle, towards(point)).unwrap();
        let on_axis = held(Handle::Axis(0), Vec3::X * 2.0);
        assert!(on_axis.distance(Vec3::X * 2.0) < 1e-4, "{on_axis}");
        let on_plane = held(Handle::Plane(2), Vec3::new(1.0, 2.0, 0.0));
        assert!(on_plane.distance(Vec3::new(1.0, 2.0, 0.0)) < 1e-4);
    }

    /// Neither the ground, straight ahead and above, nor the axis that goes away from
    /// the eye, at its end and beyond.
    #[test]
    fn nothing_is_held_towards_the_horizon() {
        let eye = towards(Vec3::ZERO).origin;
        let held = |handle, direction| GIZMO.held(handle, towards(eye + direction));
        for direction in [Vec3::NEG_Z, Vec3::new(0.0, 0.2, -1.0)] {
            assert_eq!(held(Handle::Plane(1), direction), None);
        }
        for direction in [Vec3::NEG_Z, Vec3::new(0.0, 0.2, -1.0)] {
            assert_eq!(held(Handle::Axis(2), direction), None);
        }
    }
}
