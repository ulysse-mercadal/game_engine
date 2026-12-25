//! What makes an edge different from the others.

use edit_mesh_types::{Attribute, Domain, EditMesh, names};

/// The values of the edges of a mesh that the user gave them. What is selected or hidden does not
/// count.
pub struct EdgeMarks<'a> {
    attributes: Vec<&'a Attribute>,
    seams: Option<&'a [bool]>,
    sharp: Option<&'a [bool]>,
    creases: Option<&'a [f32]>,
}

impl<'a> EdgeMarks<'a> {
    /// Looks for the values of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn new(mesh: &'a EditMesh) -> Self {
        let is_mark =
            |it: &&Attribute| it.domain == Domain::Edge && !it.name.starts_with(names::FOR_TOOLS);
        Self {
            attributes: mesh.attributes().iter().filter(is_mark).collect(),
            seams: mesh.values(Domain::Edge, names::SEAM),
            sharp: mesh.values(Domain::Edge, names::SHARP),
            creases: mesh.values(Domain::Edge, names::CREASE),
        }
    }

    /// Whether an edge is a seam, sharp or creased.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this edge.
    pub fn is_marked(&self, edge: u32) -> bool {
        let edge = edge as usize;
        let mut marks = [self.seams, self.sharp].into_iter().flatten();
        marks.any(|marks| marks[edge]) || self.creases.is_some_and(|creases| creases[edge] > 0.0)
    }

    /// Whether two edges have the same values.
    ///
    /// # Arguments
    ///
    /// * `one` - The first edge.
    /// * `other` - The second one.
    pub fn is_same(&self, one: u32, other: u32) -> bool {
        let mut attributes = self.attributes.iter();
        attributes.all(|attribute| attribute.values.is_same(one, other))
    }
}
