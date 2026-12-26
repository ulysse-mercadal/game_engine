use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::Vec4;
use mesh_tools_types::in_parallel;
use std::borrow::Cow;

/// The color over the material at a vertex, see [`names::COLOR`]. The mean of its corners if they have their own.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each of its elements.
/// * `vertex` - The vertex.
pub(crate) fn color_at(mesh: &EditMesh, topology: &Topology, vertex: u32) -> Vec4 {
    let Some(paint) = mesh.paint() else {
        return Vec4::ZERO;
    };
    if !paint.is_by_corner() {
        return paint.at(0, vertex);
    }
    let corners = topology.vertex_corners(vertex);
    let sum: Vec4 = corners.iter().map(|corner| paint.at(*corner, vertex)).sum();
    sum / corners.len().max(1) as f32
}

/// The colors over a mesh, see [`names::COLOR`].
#[derive(Clone, Debug, PartialEq)]
pub struct MeshColors {
    /// What has them: the vertices, or the corners for two faces to have different ones at the same vertex.
    pub domain: Domain,
    /// The one of each vertex or corner.
    pub values: Vec<Vec4>,
}

impl MeshColors {
    /// Those of a mesh. Its vertices have none if it has no colors.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn of(mesh: &EditMesh) -> Self {
        let is_by_corner = mesh.paint().is_some_and(|paint| paint.is_by_corner());
        let domain = match is_by_corner {
            true => Domain::Corner,
            false => Domain::Vertex,
        };
        let values = mesh.values::<Vec4>(domain, names::COLOR);
        let values = values.map_or_else(|| vec![Vec4::ZERO; mesh.count(domain)], <[Vec4]>::to_vec);
        Self { domain, values }
    }

    /// The same ones changed one by one, several at once.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What has them.
    /// * `change` - Gives the new color, from the vertex and the color that it has there.
    pub fn changed(&self, mesh: &EditMesh, change: impl Fn(u32, Vec4) -> Vec4 + Sync) -> Self {
        let values = in_parallel(self.values.len(), |element| {
            let vertex = match self.domain {
                Domain::Corner => mesh.corner_vertex(element as u32),
                _ => element as u32,
            };
            change(vertex, self.values[element])
        });
        Self {
            domain: self.domain,
            values,
        }
    }

    /// The color of each vertex, that is the mean of its corners if they have their own.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What has them.
    /// * `topology` - What is around each of its elements.
    pub(crate) fn by_vertex(&self, mesh: &EditMesh, topology: &Topology) -> Cow<'_, [Vec4]> {
        if self.domain != Domain::Corner {
            return Cow::Borrowed(&self.values);
        }
        let means = in_parallel(mesh.count(Domain::Vertex), |vertex| {
            let corners = topology.vertex_corners(vertex as u32);
            let sum: Vec4 = corners.iter().map(|it| self.values[*it as usize]).sum();
            sum / corners.len().max(1) as f32
        });
        Cow::Owned(means)
    }
}
