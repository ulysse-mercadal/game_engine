use editor_api::{Lens, Viewpoint};
use glam::{Affine3A, EulerRot, Quat, Vec2, Vec3, Vec3Swizzles};
use scene_editor_types::Side;
use std::f32::consts::{FRAC_PI_2, PI};

/// An eye that turns around a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    pub target: Vec3,
    pub distance: f32,
    /// Angles around the vertical axis and above the horizon, in radians.
    yaw: f32,
    pitch: f32,
    pub is_orthographic: bool,
}

/// How the eye is turned to look from a side: around the vertical axis, and above the horizon.
///
/// # Arguments
///
/// * `side` - The side.
fn angles(side: Side) -> [f32; 2] {
    match side {
        Side::Front => [0.0, 0.0],
        Side::Back => [PI, 0.0],
        Side::Right => [FRAC_PI_2, 0.0],
        Side::Left => [-FRAC_PI_2, 0.0],
        Side::Top => [0.0, FRAC_PI_2],
        Side::Bottom => [0.0, -FRAC_PI_2],
    }
}

const FIELD_OF_VIEW: f32 = 0.8;
const MIN_DISTANCE: f32 = 0.01;
const MAX_DISTANCE: f32 = 1e5;
/// How far ahead along the ground an eye looks at least, out of 1, for that to tell where it is turned.
const LEAST_AHEAD: f32 = 1e-3;
/// How far a plan sees on both sides of its target, at least.
const PLAN_REACH: f32 = 1000.0;

impl Default for Orbit {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            distance: 6.0,
            yaw: 0.6,
            pitch: 0.4,
            is_orthographic: false,
        }
    }
}

impl Orbit {
    /// Follows a mouse that moved by this fraction of the height of the view.
    ///
    /// # Arguments
    ///
    /// * `moved` - How far the mouse moved.
    pub fn turn(&mut self, moved: Vec2) {
        self.yaw = (self.yaw - moved.x * 4.0) % std::f32::consts::TAU;
        self.pitch = (self.pitch + moved.y * 4.0).clamp(-FRAC_PI_2, FRAC_PI_2);
    }

    /// Moves so that the target stays under a mouse that moved by this fraction of the
    /// height of the view.
    ///
    /// # Arguments
    ///
    /// * `moved` - How far the mouse moved.
    pub fn slide(&mut self, moved: Vec2) {
        let height = self.height();
        let offset = Vec3::new(-moved.x, moved.y, 0.0) * height;
        self.target += self.rotation() * offset;
    }

    /// Gets closer when `amount` is positive.
    ///
    /// # Arguments
    ///
    /// * `amount` - How much closer. Each time that it goes up by 1, the distance is
    ///   divided by about 2.7.
    pub fn zoom(&mut self, amount: f32) {
        let distance = self.distance * (-amount).exp();
        self.distance = distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Shows a sphere as large as possible.
    ///
    /// # Arguments
    ///
    /// * `center` - The middle of the sphere.
    /// * `radius` - Its radius.
    pub fn focus(&mut self, center: Vec3, radius: f32) {
        self.target = center;
        let distance = radius / (FIELD_OF_VIEW / 2.0).sin();
        self.distance = distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Looks at the target from a side, without perspective.
    ///
    /// # Arguments
    ///
    /// * `side` - The side.
    pub fn look_from(&mut self, side: Side) {
        [self.yaw, self.pitch] = angles(side);
        self.is_orthographic = true;
    }

    /// Goes back to an eye that sees far things smaller. One that looks from a side turns, to see three of them.
    pub fn look_freely(&mut self) {
        if self.side().is_some() {
            let usual = Self::default();
            (self.yaw, self.pitch) = (usual.yaw, usual.pitch);
        }
        self.is_orthographic = false;
    }

    /// Goes where another eye is, to turn from there. It stays level. One that looks straight up or
    /// down is turned as its right side is.
    ///
    /// # Arguments
    ///
    /// * `eye` - The other eye.
    pub fn start_from(&mut self, eye: &Viewpoint) {
        let ahead = eye.place.transform_vector3(Vec3::NEG_Z).normalize_or_zero();
        let position = Vec3::from(eye.place.translation);
        if ahead == Vec3::ZERO || !position.is_finite() {
            return;
        }
        self.yaw = match ahead.xz().length() > LEAST_AHEAD {
            true => (-ahead.x).atan2(-ahead.z),
            false => {
                let right = eye.place.transform_vector3(Vec3::X);
                (-right.z).atan2(right.x)
            }
        };
        self.pitch = (-ahead.y).clamp(-1.0, 1.0).asin();
        self.is_orthographic = false;
        self.target = position + ahead * self.distance;
    }

    /// `None` in perspective, or if the user turned since.
    pub fn side(&self) -> Option<Side> {
        let own = [self.yaw, self.pitch];
        let mut sides = Side::ALL.into_iter().filter(|_| self.is_orthographic);
        sides.find(|side| angles(*side) == own)
    }

    /// Where the eye is, and how it sees.
    ///
    /// A plan has to show what is in front of the target too, even behind the eye.
    /// Moving the eye away instead would make it shake.
    pub fn viewpoint(&self) -> Viewpoint {
        let rotation = self.rotation();
        let (lens, near) = match self.is_orthographic {
            true => {
                let reach = PLAN_REACH.max(self.distance * 10.0);
                let lens = Lens::Orthographic {
                    height: self.height(),
                    far: self.distance + reach,
                };
                (lens, self.distance - reach)
            }
            false => {
                let field_of_view = FIELD_OF_VIEW;
                let lens = Lens::Perspective { field_of_view };
                (lens, self.distance * 0.01)
            }
        };
        let position = self.target + rotation * Vec3::Z * self.distance;
        Viewpoint {
            place: Affine3A::from_rotation_translation(rotation, position),
            lens,
            near,
        }
    }

    /// Of what is seen around the target.
    fn height(&self) -> f32 {
        2.0 * self.distance * (FIELD_OF_VIEW / 2.0).tan()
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

    /// What depends on the distance, such as shadows, looks at the middle of a plan.
    #[test]
    fn a_plan_is_around_its_target() {
        let mut orbit = Orbit::default();
        orbit.focus(Vec3::new(1.0, 2.0, 3.0), 50.0);
        orbit.look_from(Side::Top);
        let viewpoint = orbit.viewpoint();
        let Lens::Orthographic { far, .. } = viewpoint.lens else {
            panic!("it is a plan");
        };
        let middle = Vec3::NEG_Z * (viewpoint.near + far) / 2.0;
        let middle = viewpoint.place.transform_point3(middle);
        assert!(middle.distance(orbit.target) < 1e-3, "{middle}");
    }

    #[test]
    fn it_starts_from_another_eye() {
        let mut other = Orbit::default();
        other.turn(Vec2::new(0.4, -0.3));
        other.slide(Vec2::new(1.0, 2.0));
        let other = other.viewpoint();
        let mut orbit = Orbit {
            is_orthographic: true,
            distance: 2.0,
            ..Orbit::default()
        };
        orbit.start_from(&other);
        assert!(orbit.viewpoint().place.abs_diff_eq(other.place, 1e-4));
        assert!(!orbit.is_orthographic);
    }

    /// Where it looks does not tell how it is turned then.
    #[test]
    fn it_keeps_the_heading_of_an_eye_that_looks_straight_down_or_up() {
        for yaw in [0.0, 1.0, FRAC_PI_2, -2.0] {
            for pitch in [-FRAC_PI_2, FRAC_PI_2] {
                let rotation = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
                let eye = Viewpoint {
                    place: Affine3A::from_rotation_translation(rotation, Vec3::Y),
                    ..Orbit::default().viewpoint()
                };
                let mut orbit = Orbit::default();
                orbit.start_from(&eye);
                let place = orbit.viewpoint().place;
                let [right, expected] = [place, eye.place].map(|it| it.transform_vector3(Vec3::X));
                assert!(
                    right.distance(expected) < 1e-3,
                    "{yaw}: {right}, not {expected}"
                );
            }
        }
    }

    #[test]
    fn a_plan_shows_its_target_at_the_same_size() {
        let mut orbit = Orbit::default();
        let seen = |orbit: &Orbit, point| orbit.viewpoint().projection(1.0).project_point3(point);
        orbit.look_from(Side::Top);
        let plan = seen(&orbit, Vec3::X);
        assert_eq!(orbit.side(), Some(Side::Top));
        orbit.is_orthographic = false;
        let perspective = seen(&orbit, Vec3::X);
        assert!(plan.truncate().distance(perspective.truncate()) < 1e-4);
        assert!((0.0..=1.0).contains(&plan.z));
        assert_eq!(orbit.side(), None);
    }

    /// The target moves by less than a pixel of a large screen.
    #[test]
    fn a_plan_shows_what_is_behind_the_eye_and_does_not_shake() {
        let mut orbit = Orbit {
            is_orthographic: true,
            target: Vec3::new(3.0, 1.0, 2.0),
            distance: MIN_DISTANCE,
            ..Orbit::default()
        };
        for _ in 0..50 {
            orbit.turn(Vec2::new(0.013, 0.007));
            let projection = orbit.viewpoint().projection(1.0);
            let target = projection.project_point3(orbit.target);
            assert!(target.truncate().length() < 5e-4, "{target}");
            let behind = orbit.target + orbit.rotation() * Vec3::Z * 500.0;
            let depth = projection.project_point3(behind).z;
            assert!((0.0..=1.0).contains(&depth), "{depth}");
        }
    }

    /// It looks at where the old target is after the slide, from the eye.
    #[test]
    fn the_target_follows_the_mouse_when_sliding() {
        let mut orbit = Orbit::default();
        let old = orbit;
        orbit.slide(Vec2::new(0.25, 0.1));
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
