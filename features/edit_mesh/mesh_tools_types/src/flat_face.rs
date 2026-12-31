use edit_mesh_types::{newell_normal, triangulate};
use glam::{Vec2, Vec3};
use std::sync::OnceLock;

/// A face as it is seen from its front.
pub struct FlatFace {
    origin: Vec3,
    right: Vec3,
    up: Vec3,
    points: Vec<Vec2>,
    /// Only made when they are needed, since this is slow for many corners.
    triangles: OnceLock<Vec<[usize; 3]>>,
}

impl FlatFace {
    /// Looks at a face from its front.
    ///
    /// # Arguments
    ///
    /// * `points` - The points around it.
    pub fn new(points: &[Vec3]) -> Self {
        let normal = newell_normal(points.iter().copied()).normalize_or(Vec3::Z);
        let (right, up) = normal.any_orthonormal_pair();
        let mut face = Self {
            origin: points.first().copied().unwrap_or_default(),
            right,
            up,
            points: Vec::new(),
            triangles: OnceLock::new(),
        };
        face.points = points.iter().map(|point| face.flatten(*point)).collect();
        face
    }

    /// Where a point is seen.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    pub fn flatten(&self, point: Vec3) -> Vec2 {
        let place = point - self.origin;
        Vec2::new(place.dot(self.right), place.dot(self.up))
    }

    /// Whether a point is inside of the face.
    ///
    /// # Arguments
    ///
    /// * `point` - Where it is seen.
    pub fn contains(&self, point: Vec2) -> bool {
        let crossed = self.sides().filter(|[a, b]| {
            let is_between = (a.y > point.y) != (b.y > point.y);
            is_between && point.x < a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x)
        });
        crossed.count() % 2 == 1
    }

    /// Whether the line between two corners stays inside of the face. It does not if it touches
    /// another corner, or follows a side.
    ///
    /// # Arguments
    ///
    /// * `start` - The position of a corner among the points.
    /// * `end` - The position of another one.
    ///
    /// # Panics
    ///
    /// Panics if the face has fewer points.
    pub fn links(&self, start: usize, end: usize) -> bool {
        let is_other = |corner: &usize| *corner != start && *corner != end;
        let mut others = (0..self.points.len()).filter(is_other);
        let ends = [start, end].map(|corner| self.points[corner]);
        let near = ends[0].distance(ends[1]) * 1e-4;
        let is_touched = others.any(|other| to_line(ends, self.points[other]) <= near);
        let [start, end] = ends;
        let is_crossed = self.sides().any(|[a, b]| {
            let sides = [side(start, end, a), side(start, end, b)];
            let others = [side(a, b, start), side(a, b, end)];
            sides[0] * sides[1] < 0.0 && others[0] * others[1] < 0.0
        });
        let middle = start.midpoint(end);
        !is_touched && !is_crossed && self.contains(middle) && self.to_border(middle) > near
    }

    /// How far a point is from the closest side.
    ///
    /// # Arguments
    ///
    /// * `point` - Where it is seen.
    pub fn to_border(&self, point: Vec2) -> f32 {
        let distances = self.sides().map(|side| to_line(side, point));
        distances.fold(f32::INFINITY, f32::min)
    }

    /// How much each corner counts at a point inside of the face, so that values that change evenly
    /// over the face are right there. None of them is below zero.
    ///
    /// # Arguments
    ///
    /// * `point` - Where it is seen.
    pub fn weights(&self, point: Vec2) -> Vec<f32> {
        let count = self.points.len();
        let away = |index: usize| self.points[index % count] - point;
        if let Some(same) = (0..count).find(|index| away(*index).length_squared() < 1e-12) {
            return (0..count).map(|index| f32::from(index == same)).collect();
        }
        let half = |index: usize| (away(index).angle_to(away(index + 1)) / 2.0).tan();
        let halves: Vec<_> = (0..count).map(half).collect();
        let weights = (0..count).map(|index| {
            let sum = halves[(index + count - 1) % count] + halves[index];
            (sum / away(index).length()).min(1e6)
        });
        let weights: Vec<_> = weights.collect();
        if weights.iter().all(|weight| *weight >= 0.0) {
            return weights;
        }
        self.weights_in_triangle(point)
            .unwrap_or_else(|| weights.into_iter().map(|weight| weight.max(0.0)).collect())
    }

    /// How much each corner counts at a point, for the values to change evenly over the triangle that has the point. Only
    /// the corners of this triangle count. `None` if the face has no area.
    ///
    /// # Arguments
    ///
    /// * `point` - Where it is seen. Outside of the face, the closest triangle counts.
    fn weights_in_triangle(&self, point: Vec2) -> Option<Vec<f32>> {
        let mut weights = vec![0.0; self.points.len()];
        for (corner, share) in self.shares(point)? {
            weights[corner] = share;
        }
        Some(weights)
    }

    /// The corners of the triangle that has a point, with how much each one counts there for values to change evenly over
    /// this triangle. `None` if the face has no area.
    ///
    /// # Arguments
    ///
    /// * `point` - Where it is seen. Outside of the face, the closest triangle counts.
    pub(crate) fn shares(&self, point: Vec2) -> Option<[(usize, f32); 3]> {
        let triangles = self.triangles.get_or_init(|| {
            let points: Vec<_> = self.points.iter().map(|it| it.extend(0.0)).collect();
            triangulate(&points)
        });
        let shares = triangles.iter().filter_map(|corners| {
            let [a, b, c] = corners.map(|corner| self.points[corner]);
            let area = side(a, b, c);
            let shares = [side(b, c, point), side(c, a, point), side(a, b, point)];
            (area != 0.0).then(|| (*corners, shares.map(|share| share / area)))
        });
        let lowest = |shares: &[f32; 3]| shares.iter().copied().fold(f32::INFINITY, f32::min);
        let best = shares.max_by(|(_, one), (_, other)| lowest(one).total_cmp(&lowest(other)));
        let (corners, shares) = best?;
        Some([0, 1, 2].map(|side| (corners[side], shares[side].max(0.0))))
    }

    /// The ends of each side.
    fn sides(&self) -> impl Iterator<Item = [Vec2; 2]> {
        let nexts = self.points.iter().cycle().skip(1);
        self.points.iter().zip(nexts).map(|(a, b)| [*a, *b])
    }
}

/// How far a point is from a line.
///
/// # Arguments
///
/// * `ends` - The ends of the line.
/// * `point` - The point.
fn to_line(ends: [Vec2; 2], point: Vec2) -> f32 {
    let [a, b] = ends;
    let length = a.distance_squared(b).max(f32::MIN_POSITIVE);
    let along = ((point - a).dot(b - a) / length).clamp(0.0, 1.0);
    point.distance(a.lerp(b, along))
}

/// On which side of a line a point is: above zero on its left.
///
/// # Arguments
///
/// * `start` - A point of the line.
/// * `end` - Another one.
/// * `point` - The point.
fn side(start: Vec2, end: Vec2, point: Vec2) -> f32 {
    (end - start).perp_dot(point - start)
}
