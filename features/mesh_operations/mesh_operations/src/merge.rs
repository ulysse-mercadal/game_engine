use crate::common::{agreeing, selected};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, NearPoints, names};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Selection, groups, merge, picks, weld};
use modeling_types::{Operation, OperationError};
use std::collections::BTreeMap;

/// Makes a single vertex of those that are selected.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.merge")]
pub struct Merge {
    /// Which vertices become one, and where.
    pub place: MergeAt,
    /// Where they become one, in the mesh, when the place is given.
    pub point: Vec3,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MergeAt {
    #[default]
    Center,
    /// Each group of vertices that edges link becomes one, in its middle.
    EachPart,
    /// Where the first vertex that the user picked is.
    First,
    /// Where the last vertex that the user picked is.
    Last,
    /// At the point of the settings.
    Point,
}

impl Merge {
    /// Where a single vertex goes. `None` for the middle.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    ///
    /// # Errors
    ///
    /// Fails if the user picked no vertex, when one is needed.
    fn place(&self, mesh: &EditMesh) -> Result<Option<Vec3>, OperationError> {
        let picks = || picks(mesh, Domain::Vertex);
        let vertex = match self.place {
            MergeAt::Center | MergeAt::EachPart => return Ok(None),
            MergeAt::Point => return Ok(Some(self.point)),
            MergeAt::First => picks().first().copied(),
            MergeAt::Last => picks().last().copied(),
        };
        let vertex = vertex.ok_or_else(|| OperationError::new("click a vertex first"))?;
        Ok(Some(mesh.position(vertex)))
    }
}

impl Operation for Merge {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let place = self.place(mesh)?;
        let edges = selection.elements(Domain::Edge);
        let links = edges.map(|edge| mesh.edges()[edge as usize]);
        let part = match self.place {
            MergeAt::EachPart => groups(mesh.count(Domain::Vertex), links),
            _ => vec![0; mesh.count(Domain::Vertex)],
        };
        let vertices = selection.elements(Domain::Vertex);
        let parts = gather(vertices.map(|vertex| (part[vertex as usize], vertex)));
        if parts.is_empty() {
            return Err(OperationError::new("select at least two vertices"));
        }
        let parts = parts.into_iter().map(|vertices| {
            let place = place.unwrap_or_else(|| middle(mesh, &vertices));
            (vertices, place)
        });
        Ok(agreeing(merge(mesh, &parts.collect::<Vec<_>>())))
    }
}

/// The vertices of each group that has several.
///
/// # Arguments
///
/// * `vertices` - The group of each vertex, then the vertex.
pub(crate) fn gather(vertices: impl Iterator<Item = (u32, u32)>) -> Vec<Vec<u32>> {
    let mut parts: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    vertices.for_each(|(part, vertex)| parts.entry(part).or_default().push(vertex));
    let parts = parts.into_values();
    parts.filter(|vertices| vertices.len() > 1).collect()
}

/// The point between some vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `vertices` - The vertices, at least one.
pub(crate) fn middle(mesh: &EditMesh, vertices: &[u32]) -> Vec3 {
    let sum: Vec3 = vertices.iter().map(|vertex| mesh.position(*vertex)).sum();
    sum / vertices.len() as f32
}

/// Merges the selected vertices with the others that are at the same place. These do not move.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
/// * `distance` - How close they have to be.
pub(crate) fn merge_with_others(mesh: EditMesh, selection: &Selection, distance: f32) -> EditMesh {
    let hidden = mesh.values::<bool>(Domain::Vertex, names::HIDDEN);
    let is_hidden = |vertex: u32| hidden.is_some_and(|hidden| hidden[vertex as usize]);
    let mut near = NearPoints::new(distance);
    for (vertex, position) in (0..).zip(mesh.positions()) {
        if !selection.vertices[vertex as usize] && !is_hidden(vertex) {
            near.insert(*position, vertex);
        }
    }
    let mut groups: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for vertex in selection.elements(Domain::Vertex) {
        if let Some(other) = near.find(mesh.position(vertex)) {
            groups.entry(other).or_default().push(vertex);
        }
    }
    if groups.is_empty() {
        return mesh;
    }
    let groups = groups.into_iter().map(|(other, mut vertices)| {
        vertices.push(other);
        (vertices, mesh.position(other))
    });
    agreeing(merge(&mesh, &groups.collect::<Vec<_>>()))
}

/// Merges the selected vertices that are at the same place.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.merge_close")]
pub struct MergeClose {
    /// How close they have to be, in meters.
    pub distance: f32,
}

impl Default for MergeClose {
    fn default() -> Self {
        Self { distance: 0.0001 }
    }
}

impl Operation for MergeClose {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let is_selected = |vertex| selection.vertices[vertex as usize];
        Ok(agreeing(weld(mesh, self.distance.max(0.0), is_selected)))
    }
}
