use glam::{Vec2, Vec3};

/// The direction that a polygon faces, times twice its area. Its points do not need to
/// be on a plane. Everything is measured from the first one, to stay precise for
/// polygons that are far from the origin.
///
/// # Arguments
///
/// * `points` - The points around the polygon.
pub fn newell_normal(points: impl ExactSizeIterator<Item = Vec3> + Clone) -> Vec3 {
    let Some(first) = points.clone().next() else {
        return Vec3::ZERO;
    };
    let nexts = points.clone().skip(1).chain([first]);
    let sides = points.zip(nexts);
    sides.map(|(a, b)| (a - first).cross(b - first)).sum()
}

/// Cuts a polygon in triangles, that turn like it does. Each one has three positions in
/// `points`. There is no triangle for less than three points.
///
/// # Arguments
///
/// * `points` - The points around the polygon.
pub fn triangulate(points: &[Vec3]) -> Vec<[usize; 3]> {
    match points.len() {
        0..=2 => Vec::new(),
        3 => vec![[0, 1, 2]],
        _ => cut(&flatten(points)),
    }
}

/// Cuts a polygon with four sides where [`triangulate`] does not. `None` if this makes a triangle
/// that is turned over, or for another number of sides.
///
/// # Arguments
///
/// * `points` - The points around the polygon.
pub(crate) fn with_other_diagonal(points: &[Vec3]) -> Option<Vec<[usize; 3]>> {
    let [first, _] = triangulate(points)[..] else {
        return None;
    };
    let is_first = first.contains(&0) && first.contains(&2);
    let triangles = match is_first {
        true => [[1, 2, 3], [1, 3, 0]],
        false => [[0, 1, 2], [0, 2, 3]],
    };
    let normal = newell_normal(points.iter().copied());
    let is_seen = triangles.iter().all(|sides| {
        let sides = sides.map(|side| points[side]);
        newell_normal(sides.into_iter()).dot(normal) > 0.0
    });
    is_seen.then(|| triangles.to_vec())
}

/// The polygon as it is seen from its front.
///
/// # Arguments
///
/// * `points` - The points around the polygon.
fn flatten(points: &[Vec3]) -> Vec<Vec2> {
    let normal = newell_normal(points.iter().copied());
    let normal = normal.normalize_or(Vec3::Z);
    let (right, up) = normal.any_orthonormal_pair();
    let points = points.iter().map(|point| *point - points[0]);
    points
        .map(|it| Vec2::new(it.dot(right), it.dot(up)))
        .collect()
}

/// Takes away one corner at a time: the one that makes the best triangle among those
/// that have nothing inside. A polygon that crosses itself may have no such corner, and
/// then any of them will do.
///
/// # Arguments
///
/// * `points` - The points around the polygon, at least three.
fn cut(points: &[Vec2]) -> Vec<[usize; 3]> {
    let mut left = Left::new(points);
    let mut triangles = Vec::with_capacity(points.len() - 2);
    for count in (3..=points.len()).rev() {
        let corners = (0..points.len()).filter(|corner| !left.is_gone[*corner]);
        let best = corners.max_by(|a, b| left.qualities[*a].total_cmp(&left.qualities[*b]));
        let best = best.expect("some corners are left");
        triangles.push(left.around(best));
        if count > 3 {
            left.remove(best);
        }
    }
    triangles
}

/// What is left of a polygon.
struct Left<'a> {
    points: &'a [Vec2],
    before: Vec<usize>,
    after: Vec<usize>,
    is_gone: Vec<bool>,
    /// Of the triangle at each corner. Below everything else where it cannot be cut.
    qualities: Vec<f32>,
    /// The corners that go inside, and only these can be in the triangle of another one.
    hollow: Vec<usize>,
}

impl<'a> Left<'a> {
    /// Starts with all the corners.
    ///
    /// # Arguments
    ///
    /// * `points` - The points around the polygon.
    fn new(points: &'a [Vec2]) -> Self {
        let count = points.len();
        let mut left = Self {
            points,
            before: (0..count).map(|it| (it + count - 1) % count).collect(),
            after: (0..count).map(|it| (it + 1) % count).collect(),
            is_gone: vec![false; count],
            qualities: vec![f32::NEG_INFINITY; count],
            hollow: Vec::new(),
        };
        left.hollow = (0..count).filter(|it| left.is_hollow(*it)).collect();
        for corner in 0..count {
            left.qualities[corner] = left.quality(corner);
        }
        left
    }

    /// The corner before one, the corner itself and the one after.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn around(&self, corner: usize) -> [usize; 3] {
        [self.before[corner], corner, self.after[corner]]
    }

    /// The points of the triangle that a corner makes with those next to it.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn triangle(&self, corner: usize) -> [Vec2; 3] {
        self.around(corner).map(|index| self.points[index])
    }

    /// Whether a corner goes inside the polygon, or is flat.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn is_hollow(&self, corner: usize) -> bool {
        let [a, b, c] = self.triangle(corner);
        area(a, b, c) <= 0.0
    }

    /// How good the triangle of a corner is. Higher when it is closer to having three
    /// equal sides, and the lowest number if the corner cannot be taken away.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn quality(&self, corner: usize) -> f32 {
        let around = self.around(corner);
        let [a, b, c] = self.triangle(corner);
        let mut others = self.hollow.iter().filter(|index| !around.contains(index));
        let is_ear =
            area(a, b, c) > 0.0 && !others.any(|index| is_inside(self.points[*index], [a, b, c]));
        if !is_ear {
            return f32::NEG_INFINITY;
        }
        let sides = a.distance_squared(b) + b.distance_squared(c) + c.distance_squared(a);
        area(a, b, c) / sides.max(f32::MIN_POSITIVE)
    }

    /// Takes a corner away. Only those next to it change.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn remove(&mut self, corner: usize) {
        let [before, _, after] = self.around(corner);
        self.is_gone[corner] = true;
        self.after[before] = after;
        self.before[after] = before;
        let mut hollow = std::mem::take(&mut self.hollow);
        hollow.retain(|it| *it != corner && self.is_hollow(*it));
        self.hollow = hollow;
        for changed in [before, after] {
            self.qualities[changed] = self.quality(changed);
        }
    }
}

/// Twice the area of a triangle, negative when it turns clockwise.
///
/// # Arguments
///
/// * `a` - Its first point.
/// * `b` - Its second point.
/// * `c` - Its third point.
fn area(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    (b - a).perp_dot(c - a)
}

/// Whether a point is inside a triangle or on its border. The triangle does not turn
/// clockwise.
///
/// # Arguments
///
/// * `point` - The point.
/// * `a` - The first point of the triangle.
/// * `b` - The second point of the triangle.
/// * `c` - The third point of the triangle.
fn is_inside(point: Vec2, [a, b, c]: [Vec2; 3]) -> bool {
    area(a, b, point) >= 0.0 && area(b, c, point) >= 0.0 && area(c, a, point) >= 0.0
}
