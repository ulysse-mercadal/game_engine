use glam::Vec3;

/// How far a point is from a triangle.
///
/// # Arguments
///
/// * `point` - The point.
/// * `corners` - The triangle.
pub(crate) fn distance_to_triangle(point: Vec3, corners: [Vec3; 3]) -> f32 {
    let [a, b, c] = corners;
    let normal = (b - a).cross(c - a);
    let sides = [[a, b], [b, c], [c, a]];
    let is_inside = |[from, to]: [Vec3; 2]| (to - from).cross(point - from).dot(normal) >= 0.0;
    if normal != Vec3::ZERO && sides.into_iter().all(is_inside) {
        return (point - a).dot(normal.normalize()).abs();
    }
    let distances = sides.map(|side| distance_to_line(point, side));
    distances.into_iter().fold(f32::INFINITY, f32::min)
}

/// How far a point is from a line that has two ends.
///
/// # Arguments
///
/// * `point` - The point.
/// * `ends` - The ends of the line.
fn distance_to_line(point: Vec3, ends: [Vec3; 2]) -> f32 {
    let [from, to] = ends;
    let side = to - from;
    let along = (point - from).dot(side) / side.length_squared().max(f32::MIN_POSITIVE);
    point.distance(from + side * along.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_triangle_is_as_far_as_its_closest_point() {
        let triangle = [Vec3::ZERO, Vec3::X * 4.0, Vec3::Y * 4.0];
        let cases = [
            (Vec3::new(1.0, 1.0, 2.0), 2.0),
            (Vec3::new(2.0, -3.0, 4.0), 5.0),
            (Vec3::new(-3.0, -4.0, 0.0), 5.0),
            (Vec3::new(4.0, 4.0, 0.0), 8f32.sqrt()),
        ];
        for (point, expected) in cases {
            let distance = distance_to_triangle(point, triangle);
            assert!((distance - expected).abs() < 1e-5, "{point}: {distance}");
        }
        let flat = [Vec3::ZERO, Vec3::X, Vec3::X * 2.0];
        assert_eq!(distance_to_triangle(Vec3::new(1.5, 1.0, 0.0), flat), 1.0);
    }
}
