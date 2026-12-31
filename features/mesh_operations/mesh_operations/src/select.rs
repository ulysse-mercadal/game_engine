//! What to work on. The mesh stays the same.

mod border;
mod path;
mod pattern;
mod regions;
mod similar;
mod traits;

pub use border::{SelectBorder, SelectHoles, SelectInside};
pub use path::{SelectNext, SelectPath, SelectPrevious};
pub use pattern::{Alternate, SelectFlat, SelectMirrored, SelectRandom};
pub use regions::SelectSimilarRegions;
pub use similar::{
    EdgeTrait, FaceTrait, SelectSimilarEdges, SelectSimilarFaces, SelectSimilarVertices,
    VertexTrait,
};
pub use traits::{
    Axis, SelectByAttribute, SelectByEdges, SelectBySides, SelectInterior, SelectLoose,
    SelectNonManifold, SelectSharp, SelectSide, SelectUngrouped, Side,
};

use crate::common::{Elements, selected, with_found, with_selection, without_selection};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use mesh_tools_types::{Selection, edge_loop, edge_ring, groups};
use modeling_types::{Operation, OperationError};

/// Selects everything, or nothing.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.select_all")]
pub struct SelectAll {
    /// Whether to select everything, or nothing.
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
pub struct InvertSelection {
    /// What to look at to tell what was selected.
    pub what: Elements,
}

impl Operation for InvertSelection {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = Selection::of(mesh);
        let domain = self.what.domain();
        let list = old.list(domain);
        let selection = Selection::of_elements(mesh, domain, |it| !list[it as usize]);
        Ok(with_selection(mesh.clone(), &selection))
    }
}

/// Whether the user sees each element of a mesh, in order.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of the elements.
fn shown(mesh: &EditMesh, domain: Domain) -> impl Iterator<Item = bool> {
    let hidden = mesh.values::<bool>(domain, names::HIDDEN);
    (0..mesh.count(domain)).map(move |element| !hidden.is_some_and(|hidden| hidden[element]))
}

/// The ends of the edges that the user sees.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn shown_edges(mesh: &EditMesh) -> impl Iterator<Item = [u32; 2]> {
    let edges = shown(mesh, Domain::Edge).zip(mesh.edges());
    edges.filter_map(|(is_shown, ends)| is_shown.then_some(*ends))
}

/// Also selects what touches the selection, unless only something hidden links them.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.grow")]
pub struct Grow;

impl Operation for Grow {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = selected(mesh)?;
        let mut vertices = old.vertices.clone();
        let faces = shown(mesh, Domain::Face).zip(mesh.faces());
        for (_, face) in faces.filter(|(is_shown, _)| *is_shown) {
            if face.vertices().any(|vertex| old.vertices[vertex as usize]) {
                face.vertices()
                    .for_each(|vertex| vertices[vertex as usize] = true);
            }
        }
        for ends in shown_edges(mesh) {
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

/// Selects the whole parts of the mesh that have something selected. What is hidden links nothing.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_linked")]
pub struct SelectLinked {
    /// Starts from this vertex, and adds to what is selected.
    pub from: Option<u32>,
}

impl Operation for SelectLinked {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = Selection::of(mesh);
        let parts = groups(mesh.count(Domain::Vertex), shown_edges(mesh));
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

/// Selects the lines of edges that go on from one of them, or from the selected ones.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_loop")]
pub struct SelectLoop {
    /// The number of the edge to start from, or none for every selected edge.
    pub edge: Option<u32>,
    /// The edges beside each other instead of one after the other.
    pub is_ring: bool,
    /// Selects the faces between the edges of the ring.
    pub faces: bool,
    /// Adds to what is selected.
    pub adds: bool,
}

impl SelectLoop {
    /// The edges to start from.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    ///
    /// # Errors
    ///
    /// Fails if the mesh does not have the edge, or if none is selected.
    fn starts(&self, mesh: &EditMesh) -> Result<Vec<u32>, OperationError> {
        let starts: Vec<_> = match self.edge {
            Some(edge) if (edge as usize) < mesh.count(Domain::Edge) => vec![edge],
            Some(_) => return Err(OperationError::new("there is nothing there")),
            None => Selection::of(mesh).elements(Domain::Edge).collect(),
        };
        match starts.is_empty() {
            true => Err(OperationError::new("no edge is selected")),
            false => Ok(starts),
        }
    }

    /// The edges that follow one, with it.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `edge` - The edge.
    fn line(&self, mesh: &EditMesh, topology: &Topology, edge: u32) -> Vec<u32> {
        if !self.faces && !self.is_ring {
            return edge_loop(mesh, topology, edge);
        }
        let ring = edge_ring(mesh, topology, edge).into_iter();
        ring.map(|(edge, _)| edge).collect()
    }
}

impl Operation for SelectLoop {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let topology = Topology::new(mesh);
        let mut found = vec![false; mesh.count(Domain::Edge)];
        for edge in self.starts(mesh)? {
            if !found[edge as usize] {
                let line = self.line(mesh, &topology, edge).into_iter();
                line.for_each(|edge| found[edge as usize] = true);
            }
        }
        if !self.faces {
            let is_found = |edge: u32| found[edge as usize];
            return Ok(with_found(mesh, Elements::Edges, self.adds, is_found));
        }
        let is_between = |face: u32| {
            let face = mesh.face(face);
            face.len() == 4 && face.edges().any(|edge| found[edge as usize])
        };
        Ok(with_found(mesh, Elements::Faces, self.adds, is_between))
    }
}

/// Puts what is selected away, or the rest, to work without seeing it. What needs it goes too,
/// and so do the ends of edges and the sides of faces that nothing visible uses.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.hide")]
pub struct HideSelected {
    /// What is put away with what needs it.
    pub what: Elements,
    /// Puts away what is not selected, instead of what is.
    pub others: bool,
}

const DOMAINS: [Domain; 3] = [Domain::Vertex, Domain::Edge, Domain::Face];

impl Operation for HideSelected {
    /// When the rest is hidden, this also takes the vertices and the edges that nothing
    /// uses.
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let hidden = |domain: Domain| {
            let hidden = mesh.values::<bool>(domain, names::HIDDEN);
            let hidden = hidden.map_or_else(|| vec![false; mesh.count(domain)], <[bool]>::to_vec);
            let selected = selection.list(domain).iter();
            let is_wanted = domain == self.what.domain();
            let hidden = hidden.into_iter().zip(selected);
            let is_alone = |element: u32| match domain {
                Domain::Vertex => topology.vertex_edges(element).is_empty(),
                Domain::Edge => topology.edge_corners(element).is_empty(),
                _ => false,
            };
            let hidden = (0..)
                .zip(hidden)
                .map(|(element, (is_hidden, is_selected))| {
                    let is_gone = is_wanted || self.others && is_alone(element);
                    is_hidden || is_gone && *is_selected != self.others
                });
            hidden.collect::<Vec<_>>()
        };
        let [mut vertices, mut edges, mut faces] = DOMAINS.map(hidden);
        if self.what == Elements::Vertices {
            for (is_hidden, ends) in edges.iter_mut().zip(mesh.edges()) {
                *is_hidden |= ends.iter().any(|end| vertices[*end as usize]);
            }
        }
        for (is_hidden, face) in faces.iter_mut().zip(mesh.faces()) {
            *is_hidden |= face.edges().any(|edge| edges[edge as usize]);
        }
        let is_left = |hidden: &[bool], users: &mut dyn Iterator<Item = u32>| {
            let mut users = users.peekable();
            users.peek().is_some() && users.all(|user| hidden[user as usize])
        };
        if self.what == Elements::Faces {
            for (edge, is_hidden) in (0..).zip(&mut edges) {
                *is_hidden |= is_left(&faces, &mut topology.edge_faces(edge));
            }
        }
        if self.what != Elements::Vertices {
            for (vertex, is_hidden) in (0..).zip(&mut vertices) {
                let users = topology.vertex_edges(vertex).iter().copied();
                *is_hidden |= is_left(&edges, &mut { users });
            }
        }
        let mut mesh = mesh.clone();
        for (domain, hidden) in DOMAINS.into_iter().zip([vertices, edges, faces]) {
            let values = mesh.values_mut::<bool>(domain, names::HIDDEN);
            values.copy_from_slice(&hidden);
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
