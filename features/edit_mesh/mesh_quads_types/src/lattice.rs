use glam::{IVec2, Vec2, Vec3};

/// The two sides of the same thing, one for each of two vertices.
pub type Pair<T> = [T; 2];

/// Squares that cover the plane that touches the surface at a vertex.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// One of their corners, the closest to the vertex.
    pub place: Vec3,
    /// Where the surface looks, with a length of 1.
    pub normal: Vec3,
    /// Where one of their sides goes, with a length of 1.
    pub way: Vec3,
}

impl Frame {
    /// Where the two sides of a square go.
    fn sides(&self) -> [Vec3; 2] {
        [self.way, self.normal.cross(self.way)]
    }

    /// How far a place is along the sides, in squares.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    /// * `size` - The side of a square.
    fn steps(&self, place: Vec3, size: f32) -> Vec2 {
        let away = place - self.place;
        Vec2::from(self.sides().map(|side| side.dot(away))) / size
    }

    /// The place that is some steps along the sides.
    ///
    /// # Arguments
    ///
    /// * `steps` - How far it is, in squares.
    /// * `size` - The side of a square.
    fn corner(&self, steps: Vec2, size: f32) -> Vec3 {
        let [ahead, left] = self.sides();
        self.place + (ahead * steps.x + left * steps.y) * size
    }

    /// The corner of a square that is the closest to a place.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    /// * `size` - The side of a square.
    pub fn nearest(&self, place: Vec3, size: f32) -> Vec3 {
        self.corner(self.steps(place, size).round(), size)
    }

    /// The corners of the square around a place, with how many steps away they are.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    /// * `size` - The side of a square.
    fn around(&self, place: Vec3, size: f32) -> [(IVec2, Vec3); 4] {
        let low = self.steps(place, size).floor();
        [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].map(|corner| {
            let steps = low + corner;
            (steps.as_ivec2(), self.corner(steps, size))
        })
    }
}

/// A direction without what goes away from a surface, with a length of 1.
///
/// # Arguments
///
/// * `way` - The direction.
/// * `normal` - Where the surface looks.
pub fn flat(way: Vec3, normal: Vec3) -> Vec3 {
    let flat = way - normal * normal.dot(way);
    let flat = flat.try_normalize();
    flat.unwrap_or_else(|| normal.any_orthonormal_vector())
}

/// Two directions along surfaces, turned by quarters to be as close to each other as they can.
///
/// # Arguments
///
/// * `ways` - The directions.
/// * `normals` - Where the surfaces look.
pub fn nearest_turns(ways: Pair<Vec3>, normals: Pair<Vec3>) -> Pair<Vec3> {
    let [own, near] = [0, 1].map(|side| [ways[side], normals[side].cross(ways[side])]);
    let pairs = own.into_iter().flat_map(|own| near.map(|near| [own, near]));
    let closest = pairs.max_by(|a, b| a[0].dot(a[1]).abs().total_cmp(&b[0].dot(b[1]).abs()));
    let [own, near] = closest.unwrap_or(ways);
    [own, near * own.dot(near).signum()]
}

/// The corners of the squares of two vertices that are the closest to each other, between the two.
///
/// # Arguments
///
/// * `frames` - Their squares.
/// * `places` - Where the vertices are.
/// * `size` - The side of a square.
pub fn nearest_corners(frames: Pair<&Frame>, places: Pair<Vec3>, size: f32) -> Pair<Vec3> {
    closest(frames, places, size).map(|(_, place)| place)
}

/// How many squares there are from the corner that is the closest to a vertex to the one of another vertex.
///
/// # Arguments
///
/// * `frames` - Their squares.
/// * `size` - The side of a square.
pub fn jump(frames: Pair<&Frame>, size: f32) -> IVec2 {
    let ways = nearest_turns(
        frames.map(|frame| frame.way),
        frames.map(|frame| frame.normal),
    );
    let turned = [0, 1].map(|side| Frame {
        way: ways[side],
        ..*frames[side]
    });
    let places = frames.map(|frame| frame.place);
    let [(own, _), (near, _)] = closest([&turned[0], &turned[1]], places, size);
    own - near
}

/// The same as [`nearest_corners`], with how many steps from the first corner of its frame each of them is.
///
/// # Arguments
///
/// * `frames` - The squares of two vertices.
/// * `places` - Where the vertices are.
/// * `size` - The side of a square.
fn closest(frames: Pair<&Frame>, places: Pair<Vec3>, size: f32) -> Pair<(IVec2, Vec3)> {
    let middle = between(places, frames.map(|frame| frame.normal));
    let [own, near] = frames.map(|frame| frame.around(middle, size));
    let mut closest = [own[0], near[0]];
    let mut least = f32::MAX;
    for pair in own.into_iter().flat_map(|own| near.map(|near| [own, near])) {
        let gap = pair[0].1.distance_squared(pair[1].1);
        if gap < least {
            (least, closest) = (gap, pair);
        }
    }
    closest
}

/// The place that is on both of the planes that touch a surface at two vertices, and the closest to the two.
///
/// # Arguments
///
/// * `places` - Where the vertices are.
/// * `normals` - Where the surface looks there.
fn between(places: Pair<Vec3>, normals: Pair<Vec3>) -> Vec3 {
    /// Planes that are nearly the same meet too far.
    const LEAST: f32 = 1e-4;
    let way = places[1] - places[0];
    let turn = normals[0].dot(normals[1]);
    let heights = [normals[0].dot(way), -normals[1].dot(way)];
    let share = 1.0 / (1.0 - turn * turn + LEAST);
    let down = [
        (heights[0] - turn * heights[1]) * share,
        (heights[1] - turn * heights[0]) * share,
    ];
    places[0].midpoint(places[1]) - (normals[0] * down[0] + normals[1] * down[1]) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_that_are_turned_by_a_quarter_are_the_same() {
        let frame = |place: Vec3, way: Vec3| Frame {
            place,
            normal: Vec3::Y,
            way,
        };
        let one = frame(Vec3::ZERO, Vec3::X);
        for (place, way, count) in [
            (Vec3::X * 0.1, Vec3::Z, 0),
            (Vec3::X * 0.9, Vec3::NEG_Z, 1),
            (Vec3::new(1.1, 0.0, 1.0), Vec3::NEG_X, 2),
        ] {
            let steps = jump([&one, &frame(place, way)], 1.0);
            assert_eq!(steps.abs().element_sum(), count);
        }
    }

    #[test]
    fn the_place_between_two_planes_is_on_both() {
        let places = [Vec3::new(1.0, 2.0, 0.0), Vec3::new(2.0, 1.0, 3.0)];
        let normals = [Vec3::Y, Vec3::X];
        let middle = between(places, normals);
        assert!(middle.distance(Vec3::new(2.0, 2.0, 1.5)) < 1e-3, "{middle}");
    }
}
