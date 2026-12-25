//! A mesh whose faces are replaced one by one.

use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix};
use glam::Vec3;
use std::collections::HashSet;

/// The corners around a new face: its vertices, each with what it is made from.
pub type Around = Vec<(u32, Mix)>;

/// Changes to the faces of a mesh. The vertices of the mesh keep their numbers, and those that are
/// added come after them.
pub struct Patchwork<'a> {
    mesh: &'a EditMesh,
    /// Where each new vertex is, with what it is made from.
    points: Vec<(Vec3, Mix)>,
    /// What each face became, if it is not the same anymore.
    faces: Vec<Option<Vec<Around>>>,
    /// Faces that come from no other, with what they are made from.
    new: Vec<(Around, Mix)>,
    /// The vertices of new edges, with what they are made from.
    edges: Vec<([u32; 2], Mix)>,
    /// The ends of the edges that leave, the lowest one first.
    gone: HashSet<[u32; 2]>,
    /// The vertices that leave.
    lost: HashSet<u32>,
}

impl<'a> Patchwork<'a> {
    /// Starts with the mesh as it is.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn new(mesh: &'a EditMesh) -> Self {
        Self {
            mesh,
            points: Vec::new(),
            faces: vec![None; mesh.count(Domain::Face)],
            new: Vec::new(),
            edges: Vec::new(),
            gone: HashSet::new(),
            lost: HashSet::new(),
        }
    }

    /// The corners of a face of the mesh as it was.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    pub fn around(&self, face: u32) -> Around {
        let face = self.mesh.face(face);
        let corners = face.vertices().zip(face.indices().map(Mix::copy));
        corners.collect()
    }

    /// Whether a face is not the one of the mesh anymore.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    pub fn is_changed(&self, face: u32) -> bool {
        self.faces[face as usize].is_some()
    }

    /// Adds a vertex, and returns its number.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is.
    /// * `from` - The vertices of the mesh that it is made from.
    pub fn vertex(&mut self, place: Vec3, from: Mix) -> u32 {
        self.points.push((place, from));
        (self.mesh.count(Domain::Vertex) + self.points.len()) as u32 - 1
    }

    /// Puts other faces in the place of one.
    ///
    /// # Arguments
    ///
    /// * `face` - The face of the mesh that leaves.
    /// * `parts` - The new ones. There can be none.
    pub fn replace(&mut self, face: u32, parts: Vec<Around>) {
        self.faces[face as usize] = Some(parts);
    }

    /// Adds a face that replaces no other.
    ///
    /// # Arguments
    ///
    /// * `around` - Its corners.
    /// * `from` - The faces of the mesh that it is made from.
    pub fn add(&mut self, around: Around, from: Mix) {
        self.new.push((around, from));
    }

    /// Tells what a new edge is made from. It does not count if the edge is there already.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its vertices.
    /// * `from` - The edges of the mesh that it is made from.
    pub fn edge(&mut self, ends: [u32; 2], from: Mix) {
        self.edges.push((ends, from));
    }

    /// Takes an edge away. The faces that have it must be replaced.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its vertices.
    pub fn remove_edge(&mut self, ends: [u32; 2]) {
        let [a, b] = ends;
        self.gone.insert([a.min(b), a.max(b)]);
    }

    /// Takes a vertex away, with its edges. The faces that have it must be replaced.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn remove_vertex(&mut self, vertex: u32) {
        self.lost.insert(vertex);
    }

    /// The new mesh.
    pub fn finish(self) -> EditMesh {
        self.finish_with_numbers().0
    }

    /// The new mesh, with the number that each vertex has in it. The ones that left have none.
    pub fn finish_with_numbers(self) -> (EditMesh, Vec<Option<u32>>) {
        let count = self.mesh.count(Domain::Vertex) as u32;
        let mut builder = MeshBuilder::new(self.mesh);
        let vertices = (0..count)
            .map(|vertex| (!self.lost.contains(&vertex)).then(|| builder.copy_vertex(vertex)));
        let mut vertices: Vec<_> = vertices.collect();
        let points = (count..).zip(self.points);
        vertices.extend(points.map(|(vertex, (place, from))| {
            (!self.lost.contains(&vertex)).then(|| builder.vertex(place, from))
        }));
        for (edge, ends) in (0..).zip(self.mesh.edges()) {
            let [a, b] = *ends;
            if self.gone.contains(&[a.min(b), a.max(b)]) {
                continue;
            }
            if let [Some(a), Some(b)] = ends.map(|end| vertices[end as usize]) {
                builder.edge([a, b], Mix::copy(edge));
            }
        }
        for (ends, from) in self.edges {
            if let [Some(a), Some(b)] = ends.map(|end| vertices[end as usize]) {
                builder.edge([a, b], from);
            }
        }
        let moved = |around: Around| {
            let corners = around.into_iter();
            corners.filter_map(|(vertex, from)| Some((vertices[vertex as usize]?, from)))
        };
        for (face, parts) in (0..).zip(self.faces) {
            let Some(parts) = parts else {
                builder.copy_face(face, |vertex| vertices[vertex as usize].unwrap_or_default());
                continue;
            };
            for around in parts {
                builder.face(moved(around).collect::<Vec<_>>(), Mix::copy(face));
            }
        }
        for (around, from) in self.new {
            builder.face(moved(around).collect::<Vec<_>>(), from);
        }
        (builder.finish(), vertices)
    }
}
