use crate::marks::Marks;
use crate::places::Bounds;
use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use std::ops::Range;

/// How many faces a piece has at most.
const LARGEST: usize = 1024;

/// Faces that are close to each other.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub faces: Vec<u32>,
    /// All those of its faces.
    vertices: Vec<u32>,
    /// How many vertices, from the first one, are in no piece before this one.
    own: usize,
}

impl Piece {
    /// Its vertices. Each vertex that has a face is in a single piece.
    pub fn own_vertices(&self) -> &[u32] {
        &self.vertices[..self.own]
    }

    /// The box around its vertices.
    ///
    /// # Arguments
    ///
    /// * `positions` - Where each vertex of the mesh is.
    pub fn bounds(&self, positions: &[Vec3]) -> Bounds {
        Bounds::around(self.vertices.iter().map(|it| positions[*it as usize]))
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
        Piece {
            faces,
            vertices,
            own,
        }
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
