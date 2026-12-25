use glam::{Vec2, Vec3};

/// The direction that a polygon faces, times twice its area. Its points do not need to be on
/// a plane.
pub fn newell_normal(points: impl ExactSizeIterator<Item = Vec3> + Clone) -> Vec3 {
    let Some(first) = points.clone().next() else {
        return Vec3::ZERO;
    };
    // From its first point, for polygons that are far from the origin to stay precise.
    let nexts = points.clone().skip(1).chain([first]);
    let sides = points.zip(nexts);
    sides.map(|(a, b)| (a - first).cross(b - first)).sum()
}

/// Cuts a polygon in triangles, that turn like it does. They are positions in `points`.
pub fn triangulate(points: &[Vec3]) -> Vec<[usize; 3]> {
    match points.len() {
        0..=2 => Vec::new(),
        3 => vec![[0, 1, 2]],
        _ => cut(&flatten(points)),
    }
}

/// The polygon as it is seen from its front.
fn flatten(points: &[Vec3]) -> Vec<Vec2> {
    let normal = newell_normal(points.iter().copied());
    let normal = normal.normalize_or(Vec3::Z);
    let (right, up) = normal.any_orthonormal_pair();
    let points = points.iter().map(|point| *point - points[0]);
    points
        .map(|it| Vec2::new(it.dot(right), it.dot(up)))
        .collect()
}

/// Takes away one corner at a time: the one that makes the best triangle among those that have
/// nothing inside.
fn cut(points: &[Vec2]) -> Vec<[usize; 3]> {
    let mut left: Vec<usize> = (0..points.len()).collect();
    let mut triangles = Vec::with_capacity(points.len() - 2);
    while left.len() > 3 {
        let corners = (0..left.len()).filter(|corner| is_ear(points, &left, *corner));
        let quality = |corner: &usize| quality(points, around(&left, *corner));
        let best = corners.max_by(|a, b| quality(a).total_cmp(&quality(b)));
        // A polygon that crosses itself may have none: any corner will do.
        let best = best.unwrap_or(1);
        triangles.push(around(&left, best));
        left.remove(best);
    }
    triangles.push([left[0], left[1], left[2]]);
    triangles
}

/// The corner with those before and after.
fn around(left: &[usize], corner: usize) -> [usize; 3] {
    let count = left.len();
    [
        left[(corner + count - 1) % count],
        left[corner],
        left[(corner + 1) % count],
    ]
}

fn is_ear(points: &[Vec2], left: &[usize], corner: usize) -> bool {
    let triangle = around(left, corner);
    let [a, b, c] = triangle.map(|index| points[index]);
    if area(a, b, c) <= 0.0 {
        return false;
    }
    let mut others = left.iter().filter(|index| !triangle.contains(index));
    !others.any(|index| is_inside(points[*index], [a, b, c]))
}

/// Twice the area, negative when it turns clockwise.
fn area(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    (b - a).perp_dot(c - a)
}

fn is_inside(point: Vec2, [a, b, c]: [Vec2; 3]) -> bool {
    area(a, b, point) >= 0.0 && area(b, c, point) >= 0.0 && area(c, a, point) >= 0.0
}

/// Higher for a triangle that is closer to having three equal sides.
fn quality(points: &[Vec2], triangle: [usize; 3]) -> f32 {
    let [a, b, c] = triangle.map(|index| points[index]);
    let sides = a.distance_squared(b) + b.distance_squared(c) + c.distance_squared(a);
    area(a, b, c) / sides.max(f32::MIN_POSITIVE)
}
