use glam::{DMat3, DVec3};
use std::ops::{Add, AddAssign};

/// The sum of the squares of the distances to some planes, for any point.
#[derive(Clone, Copy, Debug)]
pub struct Quadric {
    /// The products of the directions of the planes.
    slopes: DMat3,
    /// The directions by the distances to the origin.
    offset: DVec3,
    constant: f64,
}

impl Default for Quadric {
    /// No plane.
    fn default() -> Self {
        Self {
            slopes: DMat3::ZERO,
            offset: DVec3::ZERO,
            constant: 0.0,
        }
    }
}

impl Quadric {
    /// The distance to a single plane.
    ///
    /// # Arguments
    ///
    /// * `normal` - The direction of the plane, with a length of 1.
    /// * `point` - A point of the plane.
    /// * `weight` - How much this plane counts.
    pub fn plane(normal: DVec3, point: DVec3, weight: f64) -> Self {
        let distance = -normal.dot(point);
        let weighted = normal * weight;
        Self {
            slopes: DMat3::from_cols(
                weighted * normal.x,
                weighted * normal.y,
                weighted * normal.z,
            ),
            offset: weighted * distance,
            constant: weight * distance * distance,
        }
    }

    /// The sum of the squares of the distances, each with its weight.
    ///
    /// # Arguments
    ///
    /// * `point` - Where to measure.
    pub fn error(&self, point: DVec3) -> f64 {
        let squares = point.dot(self.slopes * point) + 2.0 * self.offset.dot(point);
        (squares + self.constant).max(0.0)
    }

    /// The point with the lowest error. `None` if the planes do not meet in a single one.
    pub fn best(&self) -> Option<DVec3> {
        const FLAT: f64 = 1e-13;
        let size = self.slopes.x_axis.x + self.slopes.y_axis.y + self.slopes.z_axis.z;
        let is_solid = self.slopes.determinant() > FLAT * size * size * size;
        is_solid.then(|| self.slopes.inverse() * -self.offset)
    }
}

impl Add for Quadric {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            slopes: self.slopes + other.slopes,
            offset: self.offset + other.offset,
            constant: self.constant + other.constant,
        }
    }
}

impl AddAssign for Quadric {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_planes_meet_in_a_point() {
        let corner = DVec3::new(1.0, 2.0, 3.0);
        let planes = [DVec3::X, DVec3::Y, DVec3::Z];
        let planes = planes.map(|normal| Quadric::plane(normal, corner, 2.0));
        assert_eq!(Quadric::default().error(corner), 0.0);
        let sum = planes[0] + planes[1] + planes[2];
        assert!(sum.best().unwrap().distance(corner) < 1e-9);
        assert!((sum.error(corner + DVec3::X * 3.0) - 18.0).abs() < 1e-9);
        assert!((planes[0] + planes[1]).best().is_none());
    }
}
