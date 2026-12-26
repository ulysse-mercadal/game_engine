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

/// Where a brush may touch something.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Zone {
    Ball {
        center: Vec3,
        radius: f32,
    },
    /// What is around a line without an end.
    Line {
        /// A point of the line.
        point: Vec3,
        /// The way of the line, with a length of 1.
        direction: Vec3,
        radius: f32,
    },
}

impl Zone {
    /// Whether some points of a box can be there.
    ///
    /// # Arguments
    ///
    /// * `bounds` - The box.
    pub fn touches(&self, bounds: &Bounds) -> bool {
        match *self {
            Self::Ball { center, radius } => bounds.touches(center, radius),
            Self::Line {
                point,
                direction,
                radius,
            } => bounds.is_around([point, direction], radius),
        }
    }

    /// Whether a point is there.
    ///
    /// # Arguments
    ///
    /// * `place` - The point.
    fn has(&self, place: Vec3) -> bool {
        match *self {
            Self::Ball { center, radius } => place.distance_squared(center) <= radius * radius,
            Self::Line {
                point,
                direction,
                radius,
            } => {
                let offset = place - point;
                let along = direction * offset.dot(direction);
                (offset - along).length_squared() <= radius * radius
            }
        }
    }
}

impl<'a> Places<'a> {
    /// The vertices of a zone.
    ///
    /// # Arguments
    ///
    /// * `zone` - The zone.
    pub fn vertices(&self, zone: Zone) -> Vec<u32> {
        let vertices = self.pieces_in(zone).flat_map(Piece::own_vertices);
        let vertices = vertices.copied();
        vertices
            .filter(|vertex| zone.has(self.positions[*vertex as usize]))
            .collect()
    }

    /// The faces that may be in a zone, with some around it.
    ///
    /// # Arguments
    ///
    /// * `zone` - The zone.
    pub fn faces(&self, zone: Zone) -> Vec<u32> {
        let faces = self.pieces_in(zone).flat_map(|piece| &piece.faces);
        faces.copied().collect()
    }

    /// The pieces that may be in a zone.
    ///
    /// # Arguments
    ///
    /// * `zone` - The zone.
    fn pieces_in(&self, zone: Zone) -> impl Iterator<Item = &'a Piece> {
        let pieces = self.pieces.iter().zip(self.bounds);
        let near = pieces.filter(move |(_, bounds)| zone.touches(bounds));
        near.map(|(piece, _)| piece)
    }
}
