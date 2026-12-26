use crate::SculptSurface;
use crate::around::other_end;
use crate::nearby::{nearest, nearest_in_line};
use glam::Vec3;
use std::iter::successors;

/// Closer than this to the plane of a mirror, a vertex is on it.
const ON_PLANE: f32 = 1e-5;

/// Puts the vertices that a brush moves back on the surface of the start of the stroke, which keeps its shape.
pub(crate) struct Slide<'a> {
    pub surface: &'a SculptSurface,
    /// Where all the vertices were at the start.
    pub start: &'a [Vec3],
    /// Along which axes the other side is sculpted too.
    pub mirror: [bool; 3],
    /// See [`SculptSymmetry::free`](crate::SculptSymmetry::free).
    pub free: Vec3,
}

impl Slide<'_> {
    /// Where a vertex goes to get as close to a place as it can without leaving the surface, then the vertex of the start
    /// that it is close to. One on a border or in the middle of a mirror follows this line, and one where it turns or
    /// meets another stays where it is.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    /// * `near` - The vertex of the start that it is close to now.
    /// * `goal` - The place.
    pub(crate) fn place(&self, vertex: u32, near: u32, goal: Vec3) -> (Vec3, u32) {
        let now = self.surface.position(vertex);
        let is_on_line = self.along_line(vertex).next().is_some();
        if is_on_line && !self.can_follow(vertex) {
            return (now, near);
        }
        let (near, place) = match is_on_line {
            true => self.on_line(near, goal),
            false => self.on_faces(near, goal),
        };
        let mut place = place.unwrap_or(now);
        for axis in 0..3 {
            if self.is_on_plane(vertex, axis) {
                place[axis] = self.start[vertex as usize][axis];
            }
        }
        (now + (place - now) * self.free, near)
    }

    /// The vertex of the start that is the closest to a place along a line, and the closest place of this line.
    ///
    /// # Arguments
    ///
    /// * `near` - A vertex of this line.
    /// * `goal` - The place.
    fn on_line(&self, near: u32, goal: Vec3) -> (u32, Option<Vec3>) {
        let next = |vertex| {
            self.along_line(vertex)
                .filter(|next| self.can_follow(*next))
        };
        let near = self.walk(near, goal, next);
        let from = self.start[near as usize];
        let ends = self.along_line(near).map(|end| self.start[end as usize]);
        let places = ends.map(|end| nearest_in_line(goal, [from, end]));
        (near, nearest(goal, places))
    }

    /// The same on the faces.
    ///
    /// # Arguments
    ///
    /// * `near` - A vertex of these faces.
    /// * `goal` - The place.
    fn on_faces(&self, near: u32, goal: Vec3) -> (u32, Option<Vec3>) {
        let near = self.walk(near, goal, |vertex| self.surface.neighbors(vertex));
        let faces = self.surface.topology().vertex_faces(near);
        let places = faces.map(|face| self.surface.nearest_in_face(self.start, goal, face));
        (near, nearest(goal, places))
    }

    /// Goes from a vertex of the start to the next one for as long as it gets closer to a place.
    ///
    /// # Arguments
    ///
    /// * `from` - The first vertex.
    /// * `goal` - The place.
    /// * `next` - Gives the vertices where it can go from another one.
    fn walk<I: Iterator<Item = u32>>(&self, from: u32, goal: Vec3, next: impl Fn(u32) -> I) -> u32 {
        let distance = |vertex: u32| self.start[vertex as usize].distance_squared(goal);
        let nearer = |vertex: &u32| {
            let next = next(*vertex).min_by(|a, b| distance(*a).total_cmp(&distance(*b)));
            next.filter(|next| distance(*next) < distance(*vertex))
        };
        successors(Some(from), nearer).last().unwrap_or(from)
    }

    /// The next vertices along the border of the mesh, and along the middle of a mirror.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    fn along_line(&self, vertex: u32) -> impl Iterator<Item = u32> + '_ {
        let topology = self.surface.topology();
        let edges = topology.vertex_edges(vertex).iter();
        edges.filter_map(move |edge| {
            let end = other_end(self.surface.mesh(), *edge, vertex);
            let is_in_middle = |axis| [vertex, end].iter().all(|it| self.is_on_plane(*it, axis));
            let is_line = match topology.edge_faces(*edge).count() {
                0 => false,
                1 => true,
                _ => (0..3).any(is_in_middle),
            };
            is_line.then_some(end)
        })
    }

    /// Whether a vertex can move along its line: it is not where it meets another one, nor a corner of the border.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    fn can_follow(&self, vertex: u32) -> bool {
        self.along_line(vertex).count() == 2 && self.surface.around(vertex, self.start).is_some()
    }

    /// Whether a vertex was in the middle of a mirror.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    /// * `axis` - The number of the axis of the mirror.
    fn is_on_plane(&self, vertex: u32, axis: usize) -> bool {
        self.mirror[axis] && self.start[vertex as usize][axis].abs() < ON_PLANE
    }
}
