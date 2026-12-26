use glam::Vec3;

/// The closest point of a triangle.
///
/// # Arguments
///
/// * `point` - Where to look from.
/// * `corners` - The triangle.
pub(crate) fn nearest_in_triangle(point: Vec3, corners: [Vec3; 3]) -> Vec3 {
    let [a, b, c] = corners;
    let normal = (b - a).cross(c - a);
    let sides = [[a, b], [b, c], [c, a]];
    let is_inside = |[from, to]: [Vec3; 2]| (to - from).cross(point - from).dot(normal) >= 0.0;
    if normal != Vec3::ZERO && sides.into_iter().all(is_inside) {
        let normal = normal.normalize();
        return point - normal * (point - a).dot(normal);
    }
    nearest(point, sides.map(|side| nearest_in_line(point, side))).unwrap_or(a)
}

/// The closest point of a line that has two ends.
///
/// # Arguments
///
/// * `point` - Where to look from.
/// * `ends` - The ends of the line.
pub(crate) fn nearest_in_line(point: Vec3, ends: [Vec3; 2]) -> Vec3 {
    let [from, to] = ends;
    let side = to - from;
    let along = (point - from).dot(side) / side.length_squared().max(f32::MIN_POSITIVE);
    from + side * along.clamp(0.0, 1.0)
}

/// The closest of several points. `None` if there is none.
///
/// # Arguments
///
/// * `point` - Where to look from.
/// * `others` - The points.
pub(crate) fn nearest(point: Vec3, others: impl IntoIterator<Item = Vec3>) -> Option<Vec3> {
    let distance = |other: &Vec3| other.distance_squared(point);
    let others = others.into_iter();
    others.min_by(|a, b| distance(a).total_cmp(&distance(b)))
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
            let distance = nearest_in_triangle(point, triangle).distance(point);
            assert!((distance - expected).abs() < 1e-5, "{point}: {distance}");
        }
        let flat = [Vec3::ZERO, Vec3::X, Vec3::X * 2.0];
        assert_eq!(
            nearest_in_triangle(Vec3::new(1.5, 1.0, 0.0), flat),
            Vec3::X * 1.5
        );
    }
}
