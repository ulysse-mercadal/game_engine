use edit_mesh_types::{EditMesh, MeshBuilder, Mix};

/// The parts of a mesh that stay. Those that stay only use others that do.
pub struct Kept {
    pub vertices: Vec<bool>,
    pub edges: Vec<bool>,
    pub faces: Vec<bool>,
}

impl Kept {
    /// Whether the mesh does not change.
    pub fn is_all(&self) -> bool {
        let mut lists = [&self.vertices, &self.edges, &self.faces].into_iter();
        lists.all(|list| !list.contains(&false))
    }

    /// The mesh with only what stays.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    ///
    /// # Panics
    ///
    /// Panics if the lists are for another mesh.
    pub fn of(&self, mesh: &EditMesh) -> EditMesh {
        let mut builder = MeshBuilder::new(mesh);
        let vertices = (0..).zip(&self.vertices);
        let vertices: Vec<_> = vertices
            .map(|(vertex, keeps)| keeps.then(|| builder.copy_vertex(vertex)))
            .collect();
        for (edge, ends) in (0..).zip(mesh.edges()) {
            let ends = ends.map(|end| vertices[end as usize]);
            if let ([Some(a), Some(b)], true) = (ends, self.edges[edge as usize]) {
                builder.edge([a, b], Mix::copy(edge));
            }
        }
        for face in (0..).zip(&self.faces).filter(|(_, keeps)| **keeps) {
            builder.copy_face(face.0, |vertex| {
                vertices[vertex as usize].unwrap_or_default()
            });
        }
        builder.finish()
    }
}
