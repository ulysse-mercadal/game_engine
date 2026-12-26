use crate::marks::Marks;
use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use mesh_tools_types::Ray;
use std::ops::Range;

/// How many faces a piece has at most.
const LARGEST: usize = 1024;

/// Faces that are close to each other, in a box.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub faces: Vec<u32>,
    /// All those of its faces.
    vertices: Vec<u32>,
    /// How many vertices, from the first one, are in no piece before this one.
    own: usize,
    low: Vec3,
    high: Vec3,
}

impl Piece {
    /// Its vertices. Each vertex that has a face is in a single piece.
    pub fn own_vertices(&self) -> &[u32] {
        &self.vertices[..self.own]
    }

    /// Fits the box to the vertices.
    ///
    /// # Arguments
    ///
    /// * `positions` - Where each vertex of the mesh is.
    pub fn fit(&mut self, positions: &[Vec3]) {
        let points = self.vertices.iter().map(|it| positions[*it as usize]);
        let nothing = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        (self.low, self.high) = points.fold(nothing, |(low, high), it| (low.min(it), high.max(it)));
    }

    /// Whether a part of the box is in a ball.
    ///
    /// # Arguments
    ///
    /// * `center` - The middle of the ball.
    /// * `radius` - Its radius.
    pub fn touches(&self, center: Vec3, radius: f32) -> bool {
        center.distance_squared(center.clamp(self.low, self.high)) <= radius * radius
    }

    /// Whether the box can have something close to a line.
    ///
    /// # Arguments
    ///
    /// * `line` - A point of the line, then its direction, with a length of 1.
    /// * `radius` - How far from the line to look.
    pub fn is_around(&self, line: [Vec3; 2], radius: f32) -> bool {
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

/// Cuts the faces of a mesh in pieces, with the number of the piece of each face. Those that are hidden are in
/// none.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub(crate) fn cut(mesh: &EditMesh) -> (Vec<Piece>, Vec<Option<u32>>) {
    let count = mesh.count(Domain::Face);
    let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
    let faces = (0..count as u32).filter(|face| hidden.is_none_or(|it| !it[*face as usize]));
    let mut faces: Vec<_> = faces.map(|face| (mesh.face_center(face), face)).collect();
    let mut ranges = Vec::new();
    halve(&mut faces, 0, &mut ranges);
    let mut piece_of_face = vec![None; count];
    let mut is_taken = vec![false; mesh.count(Domain::Vertex)];
    let mut marks = Marks::new(is_taken.len());
    let pieces = ranges.into_iter().enumerate().map(|(index, range)| {
        let faces: Vec<_> = faces[range].iter().map(|(_, face)| *face).collect();
        for face in &faces {
            piece_of_face[*face as usize] = Some(index as u32);
        }
        let vertices = faces.iter().flat_map(|face| mesh.face(*face).vertices());
        let vertices = marks.once(vertices).into_iter();
        let (mut vertices, others): (Vec<_>, Vec<_>) =
            vertices.partition(|vertex| !is_taken[*vertex as usize]);
        for vertex in &vertices {
            is_taken[*vertex as usize] = true;
        }
        let own = vertices.len();
        vertices.extend(others);
        let mut piece = Piece {
            faces,
            vertices,
            own,
            low: Vec3::ZERO,
            high: Vec3::ZERO,
        };
        piece.fit(mesh.positions());
        piece
    });
    (pieces.collect(), piece_of_face)
}

/// Sorts faces so that those of a piece follow each other: cuts them in two along the longest side, until there
/// are few enough.
///
/// # Arguments
///
/// * `faces` - The middle and the number of each face.
/// * `first` - Where these faces are among all of them.
/// * `ranges` - Gets where each piece is.
fn halve(faces: &mut [(Vec3, u32)], first: usize, ranges: &mut Vec<Range<usize>>) {
    if faces.len() <= LARGEST {
        if !faces.is_empty() {
            ranges.push(first..first + faces.len());
        }
        return;
    }
    let nothing = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    let centers = faces.iter().map(|(center, _)| *center);
    let (low, high) = centers.fold(nothing, |(low, high), it| (low.min(it), high.max(it)));
    let axis = (high - low).max_position();
    let half = faces.len() / 2;
    faces.select_nth_unstable_by(half, |(a, _), (b, _)| a[axis].total_cmp(&b[axis]));
    let (start, end) = faces.split_at_mut(half);
    halve(start, first, ranges);
    halve(end, first + half, ranges);
}
