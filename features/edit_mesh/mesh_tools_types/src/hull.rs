//! The smallest convex shape around points.

use glam::{DVec3, Vec3};
use std::collections::HashMap;

/// A shape is flat if it is not thicker than this many times what cannot be told apart. Both of its
/// sides would be the same face otherwise.
const FLAT: f64 = 8.0;

/// A triangle of the hull while it grows.
struct Side {
    corners: [u32; 3],
    /// Outside, of length 1.
    normal: DVec3,
    /// The points in front of it, that are not in the hull yet.
    outside: Vec<u32>,
    is_gone: bool,
}

/// The hull while it grows. Edges have the triangle on their left.
struct Hull<'a> {
    points: &'a [DVec3],
    sides: Vec<Side>,
    left_of: HashMap<[u32; 2], usize>,
    /// Closer than this to a plane, a point is on it.
    near: f64,
}

/// What is around some points.
pub enum Around {
    /// Triangles that look outside.
    Solid(Vec<[u32; 3]>),
    /// The points around a flat shape.
    Flat(Vec<u32>),
    /// They are all on a line.
    Nothing,
}

/// Finds the smallest convex shape around points. Points that are on its surface, but not at a
/// corner, are left out.
///
/// # Arguments
///
/// * `points` - The points.
pub fn hull(points: &[Vec3]) -> Around {
    let points: Vec<_> = points.iter().map(|point| point.as_dvec3()).collect();
    let largest = points.iter().map(|point| point.abs().max_element());
    let near = largest.fold(0.0, f64::max) * 4.0 * f64::from(f32::EPSILON);
    let Some([a, b]) =
        farthest_pair(&points).filter(|[a, b]| points[*a].distance(points[*b]) > near)
    else {
        return Around::Nothing;
    };
    let along = (points[b] - points[a]).normalize();
    let from_line = |point: DVec3| (point - points[a]).cross(along).length();
    let c = farthest(&points, from_line);
    if from_line(points[c]) <= near {
        return Around::Nothing;
    }
    let normal = along.cross(points[c] - points[a]).normalize();
    let from_plane = |point: DVec3| (point - points[a]).dot(normal);
    let d = farthest(&points, |point| from_plane(point).abs());
    if from_plane(points[d]).abs() <= near * FLAT {
        return Around::Flat(outline(&points, normal, near));
    }
    let [b, c] = match from_plane(points[d]) > 0.0 {
        true => [c, b],
        false => [b, c],
    };
    let mut hull = Hull {
        points: &points,
        sides: Vec::new(),
        left_of: HashMap::new(),
        near,
    };
    hull.start([a, b, c, d].map(|it| it as u32));
    hull.grow();
    let sides = hull.sides.into_iter().filter(|side| !side.is_gone);
    Around::Solid(sides.map(|side| side.corners).collect())
}

impl Hull<'_> {
    /// Makes the first four triangles, and gives them the points.
    ///
    /// # Arguments
    ///
    /// * `corners` - Four points. The last one is behind the triangle of the others.
    fn start(&mut self, corners: [u32; 4]) {
        let [a, b, c, d] = corners;
        let sides = [[a, b, c], [a, d, b], [b, d, c], [c, d, a]].map(|corners| self.add(corners));
        let others = (0..self.points.len() as u32).filter(|point| !corners.contains(point));
        self.share(others.collect(), &sides);
    }

    /// Takes the farthest point in front of each triangle, until there is none.
    fn grow(&mut self) {
        let mut next = 0;
        while next < self.sides.len() {
            let side = &self.sides[next];
            let distance = |point: &&u32| self.distance(side, **point);
            let farthest = side.outside.iter();
            let farthest = farthest.max_by(|a, b| distance(a).total_cmp(&distance(b)));
            match farthest.copied().filter(|_| !side.is_gone) {
                Some(point) => self.reach(point, next),
                None => next += 1,
            }
        }
    }

    /// Makes the hull reach a point: the triangles that it sees leave, and new ones link it to
    /// what is around them.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    /// * `side` - A triangle that has it in front.
    fn reach(&mut self, point: u32, side: usize) {
        let mut waiting = vec![side];
        let mut border = Vec::new();
        let mut loose = Vec::new();
        self.sides[side].is_gone = true;
        while let Some(side) = waiting.pop() {
            loose.append(&mut self.sides[side].outside);
            let [a, b, c] = self.sides[side].corners;
            for [a, b] in [[a, b], [b, c], [c, a]] {
                let other = self.left_of[&[b, a]];
                if self.sides[other].is_gone {
                    continue;
                }
                match self.distance(&self.sides[other], point) > 0.0 {
                    true => {
                        self.sides[other].is_gone = true;
                        waiting.push(other);
                    }
                    false => border.push([a, b]),
                }
            }
        }
        let sides: Vec<_> = border
            .into_iter()
            .map(|[a, b]| self.add([a, b, point]))
            .collect();
        loose.retain(|other| *other != point);
        self.share(loose, &sides);
    }

    /// Adds a triangle, and returns its number.
    ///
    /// # Arguments
    ///
    /// * `corners` - Its points. They turn left as they are seen from outside.
    fn add(&mut self, corners: [u32; 3]) -> usize {
        let [a, b, c] = corners;
        let place = |point: u32| self.points[point as usize];
        let normal = (place(b) - place(a)).cross(place(c) - place(a));
        let side = self.sides.len();
        self.sides.push(Side {
            corners,
            normal: normal.normalize_or_zero(),
            outside: Vec::new(),
            is_gone: false,
        });
        for ends in [[a, b], [b, c], [c, a]] {
            self.left_of.insert(ends, side);
        }
        side
    }

    /// Gives points to the triangles that have them in front. The others are inside.
    ///
    /// # Arguments
    ///
    /// * `points` - The points.
    /// * `sides` - The triangles.
    fn share(&mut self, points: Vec<u32>, sides: &[usize]) {
        for point in points {
            let mut sides = sides.iter();
            let seen = sides.find(|side| self.distance(&self.sides[**side], point) > self.near);
            if let Some(side) = seen {
                self.sides[*side].outside.push(point);
            }
        }
    }

    /// How far a point is in front of a triangle.
    ///
    /// # Arguments
    ///
    /// * `side` - The triangle.
    /// * `point` - The point.
    fn distance(&self, side: &Side, point: u32) -> f64 {
        let start = self.points[side.corners[0] as usize];
        (self.points[point as usize] - start).dot(side.normal)
    }
}

/// The point where a number is the largest.
///
/// # Arguments
///
/// * `points` - The points, at least one.
/// * `number` - Gives the number of a point.
fn farthest(points: &[DVec3], number: impl Fn(DVec3) -> f64) -> usize {
    let numbers = points.iter().map(|point| number(*point)).enumerate();
    let largest = numbers.max_by(|a, b| a.1.total_cmp(&b.1));
    largest.map_or(0, |(point, _)| point)
}

/// Two points that are far from each other. `None` if there is no point.
///
/// # Arguments
///
/// * `points` - The points.
fn farthest_pair(points: &[DVec3]) -> Option<[usize; 2]> {
    let first = *points.first()?;
    let one = farthest(points, |point| point.distance_squared(first));
    let other = farthest(points, |point| point.distance_squared(points[one]));
    Some([one, other])
}

/// The corners around points that are on a plane, in order. They turn left as they are seen from
/// the front of the plane.
///
/// # Arguments
///
/// * `points` - The points.
/// * `normal` - Where the plane looks, of length 1.
/// * `near` - How far from a line a point is still on it.
fn outline(points: &[DVec3], normal: DVec3, near: f64) -> Vec<u32> {
    let right = normal.any_orthonormal_vector();
    let up = normal.cross(right);
    let seen = |point: u32| {
        let place = points[point as usize];
        glam::DVec2::new(place.dot(right), place.dot(up))
    };
    let mut order: Vec<_> = (0..points.len() as u32).collect();
    order.sort_by(|a, b| {
        let [a, b] = [a, b].map(|it| seen(*it));
        a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y))
    });
    let half = |order: &mut dyn Iterator<Item = u32>| {
        let mut line: Vec<u32> = Vec::new();
        for point in order {
            while let [.., before, last] = line[..] {
                let along = seen(point) - seen(before);
                let is_left = along.perp_dot(seen(last) - seen(before)) < -near * along.length();
                if is_left {
                    break;
                }
                line.pop();
            }
            line.push(point);
        }
        line.pop();
        line
    };
    let mut line = half(&mut order.iter().copied());
    line.extend(half(&mut order.iter().rev().copied()));
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points that look like they are at random, always the same.
    ///
    /// # Arguments
    ///
    /// * `count` - How many there are.
    fn cloud(count: u32) -> Vec<Vec3> {
        let part = |index: u32, step: u32| (index * step % 1009) as f32 / 1009.0 - 0.5;
        let points = (1..=count).map(|it| Vec3::new(part(it, 577), part(it, 131), part(it, 293)));
        points.collect()
    }

    /// Checks that triangles close a shape, and have every point behind them.
    ///
    /// # Arguments
    ///
    /// * `points` - The points.
    /// * `sides` - The triangles.
    fn assert_around(points: &[Vec3], sides: &[[u32; 3]]) {
        let mut edges = std::collections::HashSet::new();
        for [a, b, c] in sides {
            for edge in [[a, b], [b, c], [c, a]] {
                assert!(edges.insert(edge), "{edge:?} is there twice");
            }
            let [a, b, c] = [a, b, c].map(|it| points[*it as usize]);
            let normal = (b - a).cross(c - a).normalize();
            assert!(points.iter().all(|it| (it - a).dot(normal) < 1e-5));
        }
        assert!(edges.iter().all(|[a, b]| edges.contains(&[*b, *a])));
    }

    #[test]
    fn every_point_is_inside() {
        for count in [4, 5, 20, 400] {
            let points = cloud(count);
            let Around::Solid(sides) = hull(&points) else {
                panic!("it is not solid");
            };
            assert_around(&points, &sides);
        }
        let ball = cloud(300).into_iter().map(Vec3::normalize_or_zero);
        let ball: Vec<_> = ball.collect();
        let Around::Solid(sides) = hull(&ball) else {
            panic!("it is not solid");
        };
        assert_around(&ball, &sides);
    }

    /// Many of them are in the planes of the sides.
    #[test]
    fn points_of_a_grid_make_a_cube() {
        let steps = 0..5 * 5 * 5;
        let place = |it: i32| Vec3::new((it % 5) as f32, (it / 5 % 5) as f32, (it / 25) as f32);
        let points: Vec<_> = steps.map(place).collect();
        let Around::Solid(sides) = hull(&points) else {
            panic!("it is not solid");
        };
        assert_around(&points, &sides);
        assert_eq!(sides.len(), 12);
    }

    #[test]
    fn flat_points_have_an_outline() {
        let steps = 0..16;
        let points: Vec<_> = steps
            .map(|it| Vec3::new((it % 4) as f32, 2.0, (it / 4) as f32))
            .collect();
        let Around::Flat(mut line) = hull(&points) else {
            panic!("it is not flat");
        };
        line.sort_unstable();
        assert_eq!(line, [0, 3, 12, 15]);
        assert!(matches!(hull(&points[..4]), Around::Nothing));
        assert!(matches!(hull(&[]), Around::Nothing));
        assert!(matches!(hull(&[Vec3::ONE; 5]), Around::Nothing));
    }
}
