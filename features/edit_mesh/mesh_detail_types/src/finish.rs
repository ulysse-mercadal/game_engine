use crate::surface::{DetailSurface, loose_edges};
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix};

impl DetailSurface {
    /// The mesh that the surface is now. The faces that did not change stay as they were, and those that did are triangles.
    ///
    /// All the values of the vertices, the corners and the faces follow. An edge that is still there keeps its own, as
    /// well as the parts of one that is sharp, a seam, or anything else. The other ones have none.
    pub fn mesh(&self) -> EditMesh {
        let mut builder = MeshBuilder::new(&self.base);
        let is_loose = self.loose_vertices();
        let sources = self.places.iter().zip(&self.from).enumerate();
        let vertices = sources.map(|(vertex, (place, from))| {
            let is_there = !self.around[vertex].is_empty() || is_loose.get(vertex) == Some(&true);
            is_there.then(|| builder.vertex(*place, from.clone()))
        });
        let vertices: Vec<_> = vertices.collect();
        self.copy_edges(&mut builder, &vertices);
        let vertex = |old: u32| vertices[old as usize].unwrap_or_default();
        for (face, _) in (0..).zip(&self.is_whole).filter(|(_, is_it)| **is_it) {
            builder.copy_face(face, vertex);
        }
        let triangles = self.triangles.iter().flatten();
        for triangle in triangles.filter(|it| !self.is_whole[it.face as usize]) {
            let corners = triangle.vertices.map(vertex).into_iter();
            builder.face(corners.zip(triangle.from.clone()), Mix::copy(triangle.face));
        }
        builder.finish()
    }

    /// Whether each vertex of the mesh that the surface comes from has no face.
    fn loose_vertices(&self) -> Vec<bool> {
        let mut is_loose = vec![true; self.base.count(Domain::Vertex)];
        for vertex in self.base.faces().flat_map(|face| face.vertices()) {
            is_loose[vertex as usize] = false;
        }
        is_loose
    }

    /// Adds the edges that are still as they were.
    ///
    /// # Arguments
    ///
    /// * `builder` - Where to add them.
    /// * `vertices` - What each vertex is there, or none if it is gone.
    fn copy_edges(&self, builder: &mut MeshBuilder, vertices: &[Option<u32>]) {
        let edges = self.base.edges().iter().zip(loose_edges(&self.base));
        for (edge, (ends, is_loose)) in (0..).zip(edges) {
            let new = ends.map(|end| vertices[end as usize]);
            if let [Some(one), Some(other)] = new
                && !self.marks.has(*ends)
                && (is_loose || !self.along(*ends).is_empty())
            {
                builder.edge([one, other], Mix::copy(edge));
            }
        }
        for (ends, from) in self.marks.all() {
            if let [Some(one), Some(other)] = ends.map(|end| vertices[end as usize]) {
                builder.edge([one, other], from);
            }
        }
    }
}
