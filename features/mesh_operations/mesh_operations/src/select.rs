//! What to work on. The mesh stays the same.

use crate::common::{selected, with_selection, without_selection};
use crate::faces::parts;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use mesh_tools_types::{Selection, edge_loop, edge_ring};
use modeling_types::{Operation, OperationError};

/// Selects everything, or nothing.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.select_all")]
pub struct SelectAll {
    pub is_selected: bool,
}

impl Default for SelectAll {
    fn default() -> Self {
        Self { is_selected: true }
    }
}

impl Operation for SelectAll {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = Selection::of_vertices(mesh, |_| self.is_selected);
        Ok(with_selection(mesh.clone(), &selection))
    }
}

/// Selects what was not.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.invert_selection")]
pub struct InvertSelection;

impl Operation for InvertSelection {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = Selection::of(mesh);
        // With faces, those next to the selected ones share their vertices.
        let selection = match old.faces.contains(&true) {
            true => Selection::of_faces(mesh, |face| !old.faces[face as usize]),
            false => Selection::of_vertices(mesh, |vertex| !old.vertices[vertex as usize]),
        };
        Ok(with_selection(mesh.clone(), &selection))
    }
}

/// Also selects what touches the selection.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.grow")]
pub struct Grow;

impl Operation for Grow {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = selected(mesh)?;
        let mut vertices = old.vertices.clone();
        for face in mesh.faces() {
            if face.vertices().any(|vertex| old.vertices[vertex as usize]) {
                face.vertices()
                    .for_each(|vertex| vertices[vertex as usize] = true);
            }
        }
        for ends in mesh.edges() {
            if ends.iter().any(|end| old.vertices[*end as usize]) {
                ends.iter().for_each(|end| vertices[*end as usize] = true);
            }
        }
        let selection = Selection::of_vertices(mesh, |vertex| vertices[vertex as usize]);
        Ok(with_selection(mesh.clone(), &selection))
    }
}

/// Leaves out what is on the border of the selection.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.shrink")]
pub struct Shrink;

impl Operation for Shrink {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = selected(mesh)?;
        let mut vertices = old.vertices.clone();
        for face in mesh.faces() {
            if face.vertices().any(|vertex| !old.vertices[vertex as usize]) {
                face.vertices()
                    .for_each(|vertex| vertices[vertex as usize] = false);
            }
        }
        for ends in mesh.edges() {
            if ends.iter().any(|end| !old.vertices[*end as usize]) {
                ends.iter().for_each(|end| vertices[*end as usize] = false);
            }
        }
        let selection = Selection::of_vertices(mesh, |vertex| vertices[vertex as usize]);
        Ok(with_selection(mesh.clone(), &selection))
    }
}

/// Selects the whole parts of the mesh that have something selected.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_linked")]
pub struct SelectLinked {
    /// Starts from this vertex, and adds to what is selected.
    pub from: Option<u32>,
}

impl Operation for SelectLinked {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = Selection::of(mesh);
        let parts = parts(mesh);
        let mut is_wanted = vec![false; parts.len()];
        match self.from {
            Some(vertex) if (vertex as usize) < parts.len() => {
                is_wanted[parts[vertex as usize] as usize] = true;
            }
            Some(_) => return Err(OperationError::new("there is nothing there")),
            None => {
                for vertex in selected(mesh)?.elements(Domain::Vertex) {
                    is_wanted[parts[vertex as usize] as usize] = true;
                }
            }
        }
        let selection = Selection::of_vertices(mesh, |vertex| {
            let part = parts[vertex as usize];
            is_wanted[part as usize] || old.vertices[vertex as usize]
        });
        Ok(with_selection(mesh.clone(), &selection))
    }
}

/// Selects the line of edges that goes on from one of them.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_loop")]
pub struct SelectLoop {
    pub edge: u32,
    /// The edges beside each other instead of one after the other.
    pub is_ring: bool,
    /// Selects the faces between the edges of the ring.
    pub faces: bool,
    /// Adds to what is selected.
    pub adds: bool,
}

impl Operation for SelectLoop {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if self.edge as usize >= mesh.count(Domain::Edge) {
            return Err(OperationError::new("there is nothing there"));
        }
        let topology = Topology::new(mesh);
        let mut is_wanted = match self.adds {
            true => Selection::of(mesh),
            false => Selection::of_vertices(mesh, |_| false),
        };
        let selection = if self.faces || self.is_ring {
            let ring = edge_ring(mesh, &topology, self.edge);
            let ring: Vec<_> = ring.into_iter().map(|(edge, _)| edge).collect();
            if self.faces {
                let faces = ring.iter().flat_map(|edge| topology.edge_faces(*edge));
                let faces = faces.filter(|face| mesh.face(*face).len() == 4);
                faces.for_each(|face| is_wanted.faces[face as usize] = true);
                Selection::of_faces(mesh, |face| is_wanted.faces[face as usize])
            } else {
                ring.iter()
                    .for_each(|edge| is_wanted.edges[*edge as usize] = true);
                Selection::of_edges(mesh, |edge| is_wanted.edges[edge as usize])
            }
        } else {
            let line = edge_loop(mesh, &topology, self.edge);
            line.iter()
                .for_each(|edge| is_wanted.edges[*edge as usize] = true);
            Selection::of_edges(mesh, |edge| is_wanted.edges[edge as usize])
        };
        Ok(with_selection(mesh.clone(), &selection))
    }
}

/// Puts what is selected away, or the rest, to work without seeing it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.hide")]
pub struct HideSelected {
    pub others: bool,
}

const DOMAINS: [Domain; 3] = [Domain::Vertex, Domain::Edge, Domain::Face];

impl Operation for HideSelected {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let mut mesh = mesh.clone();
        let gone = selection
            .vertices
            .iter()
            .map(|is_selected| *is_selected != self.others);
        let gone: Vec<_> = gone.collect();
        let edges: Vec<_> = (mesh.edges().iter().enumerate())
            .map(|(edge, ends)| match self.others {
                true => ends.iter().any(|end| gone[*end as usize]),
                false => selection.edges[edge] || ends.iter().all(|end| gone[*end as usize]),
            })
            .collect();
        let faces: Vec<_> = (mesh.faces().enumerate())
            .map(|(index, face)| match self.others {
                true => !selection.faces[index],
                false => {
                    selection.faces[index] || face.vertices().all(|vertex| gone[vertex as usize])
                }
            })
            .collect();
        // Vertices that something visible still uses stay.
        let mut vertices = gone;
        for (index, ends) in mesh.edges().iter().enumerate() {
            if !edges[index] {
                ends.iter().for_each(|end| vertices[*end as usize] = false);
            }
        }
        for (domain, new) in DOMAINS.into_iter().zip([vertices, edges, faces]) {
            let hidden = mesh.values_mut::<bool>(domain, names::HIDDEN);
            hidden
                .iter_mut()
                .zip(new)
                .for_each(|(hidden, new)| *hidden |= new);
        }
        Ok(without_selection(mesh))
    }
}

/// Shows everything that was put away, and selects it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.show")]
pub struct Shown;

impl Operation for Shown {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let hidden = |domain| {
            let hidden = mesh.values::<bool>(domain, names::HIDDEN);
            let hidden = (0..).zip(hidden.unwrap_or_default());
            hidden.filter_map(|(index, is_hidden)| is_hidden.then_some(index))
        };
        let mut vertices = Selection::of(mesh).vertices;
        hidden(Domain::Vertex).for_each(|vertex: usize| vertices[vertex] = true);
        for edge in hidden(Domain::Edge) {
            let ends = mesh.edges()[edge].iter();
            ends.for_each(|end| vertices[*end as usize] = true);
        }
        for face in hidden(Domain::Face) {
            let face = mesh.face(face as u32);
            face.vertices()
                .for_each(|vertex| vertices[vertex as usize] = true);
        }
        let mut shown = mesh.clone();
        for domain in DOMAINS {
            shown.remove_values(domain, names::HIDDEN);
        }
        let selection = Selection::of_vertices(&shown, |vertex| vertices[vertex as usize]);
        Ok(with_selection(shown, &selection))
    }
}
