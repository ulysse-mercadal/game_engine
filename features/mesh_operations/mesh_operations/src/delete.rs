use crate::common::{selected, without_selection};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder};
use engine_api::ecs::Component;
use mesh_tools_types::{Kept, Selection, rebuild};
use modeling_types::{Operation, OperationError};

/// Removes what is selected, with what cannot stay without it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.delete")]
pub struct Delete {
    /// What to remove among the selected parts.
    pub what: Removed,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Removed {
    #[default]
    Vertices,
    /// With the vertices that they leave alone.
    Edges,
    /// With the edges and the vertices that only they had.
    Faces,
    /// Edges and vertices stay.
    OnlyFaces,
    /// Edges, with the faces that have one of them. Vertices stay.
    EdgesAndFaces,
}

impl Operation for Delete {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        if self.what == Removed::Vertices {
            let mesh = without_vertices(mesh, &selection.vertices);
            return Ok(without_selection(mesh));
        }
        let others = |selected: &[bool]| selected.iter().map(|it| !it).collect::<Vec<_>>();
        let faces = match self.what {
            Removed::Edges | Removed::EdgesAndFaces => {
                let is_selected = |edge: u32| selection.edges[edge as usize];
                let faces = mesh.faces().map(|face| !face.edges().any(is_selected));
                faces.collect()
            }
            _ => others(&selection.faces),
        };
        let edges = match self.what {
            Removed::Faces => without_edges_of(mesh, &selection),
            Removed::OnlyFaces => vec![true; mesh.count(Domain::Edge)],
            _ => others(&selection.edges),
        };
        let vertices = match self.what {
            Removed::OnlyFaces | Removed::EdgesAndFaces => vec![true; mesh.count(Domain::Vertex)],
            _ => others(&selection.vertices),
        };
        let kept = Kept {
            vertices,
            edges,
            faces,
        };
        Ok(without_selection(kept.with_needs(mesh).of(mesh)))
    }
}

/// The mesh without some vertices, and without the edges and the faces that use them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `removed` - Whether to remove each vertex.
fn without_vertices(mesh: &EditMesh, removed: &[bool]) -> EditMesh {
    let mut builder = MeshBuilder::new(mesh);
    let vertices = (0..).zip(removed);
    let vertices: Vec<_> = vertices
        .map(|(vertex, is_removed)| (!is_removed).then(|| builder.copy_vertex(vertex)))
        .collect();
    rebuild(builder, |vertex| vertices[vertex as usize], |_| true).finish()
}

/// Every edge, except those of the selected faces.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
fn without_edges_of(mesh: &EditMesh, selection: &Selection) -> Vec<bool> {
    let mut keeps = vec![true; mesh.count(Domain::Edge)];
    for face in selection.elements(Domain::Face) {
        let face = mesh.face(face);
        face.edges().for_each(|edge| keeps[edge as usize] = false);
    }
    keeps
}
