use editor_api::Viewpoint;
use glam::{Affine3A, EulerRot, Quat, Vec2, Vec3};
use std::f32::consts::FRAC_PI_2;

/// An eye that turns around a point.
#[derive(Clone, Copy, Debug)]
pub struct Orbit {
    pub target: Vec3,
    pub distance: f32,
    /// Angles around the vertical axis and above the horizon, in radians.
    yaw: f32,
    pitch: f32,
}

const FIELD_OF_VIEW: f32 = 0.8;
const MIN_DISTANCE: f32 = 0.01;
const MAX_DISTANCE: f32 = 1e5;

impl Default for Orbit {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            distance: 6.0,
            yaw: 0.6,
            pitch: 0.4,
        }
    }
}

impl Orbit {
    /// Follows a mouse that moved by this fraction of the height of the view.
    pub fn turn(&mut self, moved: Vec2) {
        self.yaw = (self.yaw - moved.x * 4.0) % std::f32::consts::TAU;
        self.pitch = (self.pitch + moved.y * 4.0).clamp(-FRAC_PI_2, FRAC_PI_2);
    }

    /// Moves so that the target stays under a mouse that moved by this fraction of the
    /// height of the view.
    pub fn slide(&mut self, moved: Vec2) {
        let height = 2.0 * self.distance * (FIELD_OF_VIEW / 2.0).tan();
        let offset = Vec3::new(-moved.x, moved.y, 0.0) * height;
        self.target += self.rotation() * offset;
    }

    /// Gets closer when `amount` is positive.
    pub fn zoom(&mut self, amount: f32) {
        let distance = self.distance * (-amount).exp();
        self.distance = distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Shows a sphere as large as possible.
    pub fn focus(&mut self, center: Vec3, radius: f32) {
        self.target = center;
        let distance = radius / (FIELD_OF_VIEW / 2.0).sin();
        self.distance = distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    pub fn viewpoint(&self) -> Viewpoint {
        let rotation = self.rotation();
        let position = self.target + rotation * Vec3::Z * self.distance;
        Viewpoint {
            place: Affine3A::from_rotation_translation(rotation, position),
            field_of_view: FIELD_OF_VIEW,
            near: self.distance * 0.01,
        }
    }

    fn rotation(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, -self.pitch, 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_looks_at_its_target() {
        let mut orbit = Orbit::default();
        orbit.turn(Vec2::new(0.3, -0.2));
        orbit.focus(Vec3::new(1.0, 2.0, 3.0), 0.5);
        let place = orbit.viewpoint().place;
        let ahead = place.transform_point3(Vec3::NEG_Z * orbit.distance);
        assert!(ahead.distance(orbit.target) < 1e-4);
    }

    #[test]
    fn the_target_follows_the_mouse_when_sliding() {
        let mut orbit = Orbit::default();
        let old = orbit;
        orbit.slide(Vec2::new(0.25, 0.1));
        // Where the old target is now, from the eye.
        let seen = orbit
            .viewpoint()
            .place
            .inverse()
            .transform_point3(old.target);
        let height = -seen.z * 2.0 * (FIELD_OF_VIEW / 2.0).tan();
        assert!((seen.x / height - 0.25).abs() < 1e-4);
        assert!((seen.y / height + 0.1).abs() < 1e-4);
    }
}
