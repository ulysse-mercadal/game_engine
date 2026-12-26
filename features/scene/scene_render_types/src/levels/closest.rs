use glam::{Vec2, Vec3};
use scene_types::{Vertex, color_of, light_of};

/// A triangle with what its corners have.
#[derive(Clone, Copy)]
pub struct Triangle(pub [Vertex; 3]);

/// The closest point of some triangles, with how far it is. `None` if there are no triangles.
///
/// # Arguments
///
/// * `point` - Where to look from.
/// * `triangles` - The triangles.
pub fn closest(point: Vec3, triangles: &[Triangle]) -> Option<(f32, Vertex)> {
    let mut best: Option<(f32, &Triangle, Vec3)> = None;
    for triangle in triangles {
        let corners = triangle.0.map(|corner| Vec3::from(corner.position));
        let shares = shares(point, corners);
        let place = corners[0] * shares.x + corners[1] * shares.y + corners[2] * shares.z;
        let distance = point.distance_squared(place);
        if best.is_none_or(|(other, ..)| distance < other) {
            best = Some((distance, triangle, shares));
        }
    }
    best.map(|(distance, triangle, shares)| (distance.sqrt(), triangle.between(shares)))
}

impl Triangle {
    /// What the middle of its first side has.
    pub fn middle_of_side(&self) -> Vertex {
        self.between(Vec3::new(0.5, 0.5, 0.0))
    }

    /// What a point of it has.
    ///
    /// # Arguments
    ///
    /// * `shares` - How much each corner counts. The sum is 1.
    fn between(&self, shares: Vec3) -> Vertex {
        let shares = shares.to_array();
        let sum = |value: fn(&Vertex) -> Vec3| -> Vec3 {
            let values = self.0.iter().map(value).zip(shares);
            values.map(|(value, share)| value * share).sum()
        };
        let normal = sum(|corner| corner.normal.into());
        let light = sum(|corner| {
            let [red, green, blue, _] = corner.color;
            light_of([red, green, blue])
        });
        let [red, green, blue] = color_of(light);
        Vertex {
            position: sum(|corner| corner.position.into()).to_array(),
            normal: normal.normalize_or_zero().to_array(),
            uv: sum(|corner| Vec2::from(corner.uv).extend(0.0))
                .truncate()
                .to_array(),
            color: [red, green, blue, u8::MAX],
        }
    }
}

/// How much each corner of a triangle counts at its closest point.
///
/// # Arguments
///
/// * `point` - Where to look from.
/// * `corners` - The triangle.
fn shares(point: Vec3, corners: [Vec3; 3]) -> Vec3 {
    let [a, b, c] = corners;
    let [ab, ac, ap] = [b - a, c - a, point - a];
    let normal = ab.cross(ac);
    let size = normal.length_squared();
    let v = ap.cross(ac).dot(normal) / size;
    let w = ab.cross(ap).dot(normal) / size;
    if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
        return Vec3::new(1.0 - v - w, v, w);
    }
    let sides = [
        (a, b, Vec3::X, Vec3::Y),
        (b, c, Vec3::Y, Vec3::Z),
        (c, a, Vec3::Z, Vec3::X),
    ];
    let mut best = (f32::INFINITY, Vec3::X);
    for (from, to, first, last) in sides {
        let side = to - from;
        let along = (point - from).dot(side) / side.length_squared().max(f32::MIN_POSITIVE);
        let along = along.clamp(0.0, 1.0);
        let distance = point.distance_squared(from + side * along);
        if distance < best.0 {
            best = (distance, first.lerp(last, along));
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A triangle whose texture is its place.
    const TRIANGLE: Triangle =
        Triangle([corner([0.0, 0.0]), corner([2.0, 0.0]), corner([0.0, 2.0])]);

    /// A corner on the ground.
    ///
    /// # Arguments
    ///
    /// * `uv` - Its place and its texture.
    const fn corner(uv: [f32; 2]) -> Vertex {
        Vertex {
            position: [uv[0], 0.0, uv[1]],
            normal: [0.0, 1.0, 0.0],
            uv,
            color: Vertex::WHITE,
        }
    }

    #[test]
    fn the_closest_point_is_inside_or_on_a_side() {
        for (point, distance, uv) in [
            ([0.5, 3.0, 0.5], 3.0, [0.5, 0.5]),
            ([1.0, 0.0, -2.0], 2.0, [1.0, 0.0]),
            ([-3.0, 4.0, 0.0], 5.0, [0.0, 0.0]),
            ([2.0, 0.0, 2.0], 2f32.sqrt(), [1.0, 1.0]),
        ] {
            let found = closest(point.into(), &[TRIANGLE]).unwrap();
            assert!((found.0 - distance).abs() < 1e-5, "{found:?}");
            assert!(
                Vec2::from(found.1.uv).distance(uv.into()) < 1e-5,
                "{found:?}"
            );
        }
        assert!(closest(Vec3::ZERO, &[]).is_none());
    }
}
