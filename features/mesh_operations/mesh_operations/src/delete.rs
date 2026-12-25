use crate::common::{selected, without_selection};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix};
use engine_api::ecs::Component;
use mesh_tools_types::{Selection, rebuild};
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
}

impl Operation for Delete {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let mut keeps_edge = vec![true; mesh.count(Domain::Edge)];
        let mut keeps_face = vec![true; mesh.count(Domain::Face)];
        match self.what {
            Removed::Vertices => {
                let mesh = without_vertices(mesh, &selection.vertices);
                return Ok(without_selection(mesh));
            }
            Removed::Edges => {
                for (face, keeps) in mesh.faces().zip(&mut keeps_face) {
                    *keeps = !face.edges().any(|edge| selection.edges[edge as usize]);
                }
                for (keeps, is_selected) in keeps_edge.iter_mut().zip(&selection.edges) {
                    *keeps = !is_selected;
                }
            }
            Removed::Faces | Removed::OnlyFaces => {
                for (keeps, is_selected) in keeps_face.iter_mut().zip(&selection.faces) {
                    *keeps = !is_selected;
                }
            }
        }
        if self.what == Removed::Faces {
            keeps_edge = needed_edges(mesh, &selection, &keeps_face);
        }
        let keeps_all = self.what == Removed::OnlyFaces;
        let keeps_vertex = needed_vertices(mesh, &selection, &keeps_edge, keeps_all);
        let mut builder = MeshBuilder::new(mesh);
        let vertices = (0..).zip(keeps_vertex);
        let vertices: Vec<_> = vertices
            .map(|(vertex, keeps)| keeps.then(|| builder.copy_vertex(vertex)))
            .collect();
        for (edge, ends) in (0..).zip(mesh.edges()) {
            if let ([Some(a), Some(b)], true) = (
                ends.map(|end| vertices[end as usize]),
                keeps_edge[edge as usize],
            ) {
                builder.edge([a, b], Mix::copy(edge));
            }
        }
        for face in 0..mesh.count(Domain::Face) as u32 {
            if keeps_face[face as usize] {
                builder.copy_face(face, |vertex| vertices[vertex as usize].unwrap_or_default());
            }
        }
        Ok(without_selection(builder.finish()))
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

/// Every edge, except those that only had faces that go.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
/// * `keeps_face` - Whether each face stays.
fn needed_edges(mesh: &EditMesh, selection: &Selection, keeps_face: &[bool]) -> Vec<bool> {
    let mut is_lost = vec![false; mesh.count(Domain::Edge)];
    for face in selection.elements(Domain::Face) {
        mesh.face(face)
            .edges()
            .for_each(|edge| is_lost[edge as usize] = true);
    }
    for (face, _) in mesh.faces().zip(keeps_face).filter(|(_, keeps)| **keeps) {
        face.edges().for_each(|edge| is_lost[edge as usize] = false);
    }
    is_lost.into_iter().map(|is_lost| !is_lost).collect()
}

/// Whether each vertex stays: all of them, except the selected ones that no edge that
/// stays uses.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
/// * `keeps_edge` - Whether each edge stays.
/// * `keeps_all` - Whether vertices stay even without an edge.
fn needed_vertices(
    mesh: &EditMesh,
    selection: &Selection,
    keeps_edge: &[bool],
    keeps_all: bool,
) -> Vec<bool> {
    let mut keeps: Vec<_> = selection
        .vertices
        .iter()
        .map(|it| keeps_all || !it)
        .collect();
    for (ends, _) in mesh
        .edges()
        .iter()
        .zip(keeps_edge)
        .filter(|(_, keeps)| **keeps)
    {
        ends.iter().for_each(|end| keeps[*end as usize] = true);
    }
    keeps
}
