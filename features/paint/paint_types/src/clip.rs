//! Cuts polygons with planes.

use glam::{Vec2, Vec3};

/// A corner of a polygon seen from the eye, with the point of the image that it shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub place: Vec3,
    pub uv: Vec2,
}

/// What a few planes leave of a triangle.
#[derive(Clone, Copy, Debug, Default)]
pub struct Polygon {
    points: [Point; Self::MAX],
    count: usize,
}

impl Polygon {
    /// One more than the corners of the triangle for each plane, up to seven.
    const MAX: usize = 10;

    /// A triangle that is not cut yet.
    ///
    /// # Arguments
    ///
    /// * `corners` - In order.
    pub fn new(corners: [Point; 3]) -> Self {
        let mut polygon = Self::default();
        corners.into_iter().for_each(|corner| polygon.push(corner));
        polygon
    }

    /// The corners, in order. There are none if nothing is left.
    pub fn points(&self) -> &[Point] {
        &self.points[..self.count]
    }

    /// Adds a corner. Rounding could add corners to a thin polygon. They are not needed, so they
    /// are left out.
    ///
    /// # Arguments
    ///
    /// * `point` - It comes after the others.
    fn push(&mut self, point: Point) {
        if self.count < Self::MAX {
            self.points[self.count] = point;
            self.count += 1;
        }
    }

    /// Keeps the part where `side` is positive. It must change evenly from a point to another.
    ///
    /// # Arguments
    ///
    /// * `side` - How far a place is on the side to keep.
    pub fn cut(&self, side: impl Fn(Vec3) -> f32) -> Self {
        let mut kept = Self::default();
        let points = self.points();
        for (index, point) in points.iter().enumerate() {
            let next = &points[(index + 1) % points.len()];
            let [here, there] = [point, next].map(|point| side(point.place));
            if here >= 0.0 {
                kept.push(*point);
            }
            if (here >= 0.0) != (there >= 0.0) {
                let part = here / (here - there);
                kept.push(Point {
                    place: point.place.lerp(next.place, part),
                    uv: point.uv.lerp(next.uv, part),
                });
            }
        }
        kept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_triangle_keeps_its_image() {
        let point = |x: f32, y: f32| Point {
            place: Vec3::new(x, y, 0.0),
            uv: Vec2::new(x, y) / 4.0,
        };
        let triangle = Polygon::new([point(0.0, 0.0), point(4.0, 0.0), point(0.0, 4.0)]);
        let cut = triangle.cut(|place| 1.0 - place.x);
        assert_eq!(cut.points().len(), 4);
        assert!(
            cut.points()
                .iter()
                .all(|it| it.uv * 4.0 == it.place.truncate())
        );
        let cut = cut
            .cut(|place| place.x + 1.0)
            .cut(|place| 3.5 - place.x - place.y)
            .cut(|place| 2.0 - place.y)
            .cut(|place| place.y - 0.5);
        assert!(cut.points().len() <= Polygon::MAX);
        assert!(cut.points().iter().all(|it| it.place.y > 0.4999));
        assert!(triangle.cut(|place| -1.0 - place.x).points().is_empty());
    }
}
