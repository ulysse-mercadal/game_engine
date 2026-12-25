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
            Removed::Faces => needed_edges(mesh, &selection, &faces),
            Removed::OnlyFaces => vec![true; mesh.count(Domain::Edge)],
            _ => others(&selection.edges),
        };
        let keeps_all = matches!(self.what, Removed::OnlyFaces | Removed::EdgesAndFaces);
        let kept = Kept {
            vertices: needed_vertices(mesh, &selection, &edges, keeps_all),
            edges,
            faces,
        };
        Ok(without_selection(kept.of(mesh)))
    }
}

/// The parts of a mesh that stay. Those that stay only use others that do.
pub(crate) struct Kept {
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
