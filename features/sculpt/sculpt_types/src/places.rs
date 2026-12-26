use crate::pieces::Piece;
use glam::Vec3;
use mesh_tools_types::Ray;
use std::ops::Range;

/// A box around some vertices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bounds {
    low: Vec3,
    high: Vec3,
}

/// Where the vertices of a surface are at some moment, with what finds a part of them fast.
#[derive(Clone, Copy)]
pub(crate) struct Places<'a> {
    pub pieces: &'a [Piece],
    /// The box of each piece.
    pub bounds: &'a [Bounds],
    pub positions: &'a [Vec3],
}

impl Bounds {
    /// The smallest box around some points.
    ///
    /// # Arguments
    ///
    /// * `points` - The points.
    pub fn around(points: impl Iterator<Item = Vec3>) -> Self {
        let nothing = Self {
            low: Vec3::INFINITY,
            high: Vec3::NEG_INFINITY,
        };
        points.fold(nothing, |bounds, point| Self {
            low: bounds.low.min(point),
            high: bounds.high.max(point),
        })
    }

    /// The lowest and the highest one.
    pub fn corners(&self) -> [Vec3; 2] {
        [self.low, self.high]
    }

    /// Whether a part of the box is in a ball.
    ///
    /// # Arguments
    ///
    /// * `center` - The middle of the ball.
    /// * `radius` - Its radius.
    fn touches(&self, center: Vec3, radius: f32) -> bool {
        center.distance_squared(center.clamp(self.low, self.high)) <= radius * radius
    }

    /// Whether the box can have something close to a line.
    ///
    /// # Arguments
    ///
    /// * `line` - A point of the line, then its direction, with a length of 1.
    /// * `radius` - How far from the line to look.
    fn is_around(&self, line: [Vec3; 2], radius: f32) -> bool {
        let [point, direction] = line;
        let offset = (self.low + self.high) / 2.0 - point;
        let distance = (offset - direction * offset.dot(direction)).length();
        distance <= radius + self.low.distance(self.high) / 2.0
    }

    /// Whether a ray goes through the box.
    ///
    /// # Arguments
    ///
    /// * `ray` - The ray.
    /// * `distances` - The distances to look at.
    pub fn is_crossed(&self, ray: Ray, distances: Range<f32>) -> bool {
        ray.crosses([self.low, self.high], distances)
    }
}

impl Places<'_> {
    /// The vertices in a ball.
    ///
    /// # Arguments
    ///
    /// * `center` - The middle of the ball.
    /// * `radius` - Its radius.
    pub fn within(&self, center: Vec3, radius: f32) -> Vec<u32> {
        let is_in = |position: Vec3| position.distance_squared(center) <= radius * radius;
        self.find(|bounds| bounds.touches(center, radius), is_in)
    }

    /// The vertices around a line without an end.
    ///
    /// # Arguments
    ///
    /// * `line` - A point of the line, then its direction, with a length of 1.
    /// * `radius` - How far from the line to look.
    pub fn along_line(&self, line: [Vec3; 2], radius: f32) -> Vec<u32> {
        let [point, direction] = line;
        let is_in = |position: Vec3| {
            let offset = position - point;
            (offset - direction * offset.dot(direction)).length_squared() <= radius * radius
        };
        self.find(|bounds| bounds.is_around(line, radius), is_in)
    }

    /// The vertices of some pieces that are at some places.
    ///
    /// # Arguments
    ///
    /// * `is_near` - Whether some vertices of a box can be there.
    /// * `is_in` - Whether a place is one of these.
    fn find(&self, is_near: impl Fn(&Bounds) -> bool, is_in: impl Fn(Vec3) -> bool) -> Vec<u32> {
        let pieces = self.pieces.iter().zip(self.bounds);
        let near = pieces.filter(|(_, bounds)| is_near(bounds));
        let vertices = near.flat_map(|(piece, _)| piece.own_vertices()).copied();
        vertices
            .filter(|vertex| is_in(self.positions[*vertex as usize]))
            .collect()
    }
}
