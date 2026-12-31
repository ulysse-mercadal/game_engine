use crate::common::{Elements, agreeing, selected};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use mesh_tools_types::groups;
use modeling_types::{Operation, OperationError};
use std::collections::HashMap;

/// Removes what is selected without making a hole: the faces around become one.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.dissolve")]
pub struct Dissolve {
    /// Selected faces that touch each other become one.
    pub what: Elements,
    /// Once edges are gone, keeps the vertices that are left between two others.
    pub keeps_vertices: bool,
}

impl Operation for Dissolve {
    /// A vertex between two edges leaves without merging the faces around it.
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let is_removed = |edge: u32| {
            let [a, b] = mesh.edges()[edge as usize].map(|end| selection.vertices[end as usize]);
            let has_two_faces = topology.edge_corners(edge).len() == 2;
            has_two_faces
                && match self.what {
                    Elements::Vertices => [a, b]
                        .into_iter()
                        .zip(mesh.edges()[edge as usize])
                        .any(|(is_on, end)| is_on && topology.vertex_edges(end).len() > 2),
                    Elements::Edges => selection.edges[edge as usize],
                    Elements::Faces => topology
                        .edge_faces(edge)
                        .all(|face| selection.faces[face as usize]),
                }
        };
        let edges = 0..mesh.count(Domain::Edge) as u32;
        let removed: Vec<_> = edges.map(is_removed).collect();
        let straight = |vertex: u32| {
            let edges = topology.vertex_edges(vertex).iter();
            let left = edges.filter(|edge| !removed[**edge as usize]).count();
            let lost_some = topology.vertex_edges(vertex).len() > 2;
            selection.vertices[vertex as usize]
                && left == 2
                && match self.what {
                    Elements::Vertices => true,
                    Elements::Edges => lost_some && !self.keeps_vertices,
                    Elements::Faces => false,
                }
        };
        let vertices = 0..mesh.count(Domain::Vertex) as u32;
        let is_gone: Vec<_> = vertices.map(straight).collect();
        merge_faces(mesh, &topology, &removed, &is_gone).map(agreeing)
    }
}

/// Makes a single face of those on both sides of the edges that go. Vertices that are gone, and
/// those without an edge anymore, are left out.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `removed` - Whether each edge goes.
/// * `is_gone` - Whether each vertex goes.
///
/// # Errors
///
/// Fails if a new face would have a hole, or nothing around it, as when a closed surface goes.
fn merge_faces(
    mesh: &EditMesh,
    topology: &Topology,
    removed: &[bool],
    is_gone: &[bool],
) -> Result<EditMesh, OperationError> {
    let links = (0..).zip(removed).filter(|(_, is_removed)| **is_removed);
    let links = links.filter_map(|(edge, _)| {
        let mut faces = topology.edge_faces(edge);
        Some([faces.next()?, faces.next()?])
    });
    let group = groups(mesh.count(Domain::Face), links);
    let around = corners_around(mesh, topology, removed, &group)?;
    let mut builder = MeshBuilder::new(mesh);
    let vertices = (0..mesh.count(Domain::Vertex) as u32).map(|vertex| {
        let edges = topology.vertex_edges(vertex);
        let had_edges = !edges.is_empty();
        let is_alone = had_edges && edges.iter().all(|edge| removed[*edge as usize]);
        (!is_alone && !is_gone[vertex as usize]).then(|| builder.copy_vertex(vertex))
    });
    let vertices: Vec<_> = vertices.collect();
    for edge in (0..removed.len() as u32).filter(|edge| !removed[*edge as usize]) {
        let ends = straightened(mesh, topology, edge, removed, is_gone);
        if let Some([Some(a), Some(b)]) = ends.map(|ends| ends.map(|end| vertices[end as usize])) {
            builder.edge([a, b], Mix::copy(edge));
        }
    }
    for face in (0..group.len() as u32).filter(|face| group[*face as usize] == *face) {
        let corners = around.get(&face).ok_or_else(has_hole)?;
        let start = mesh.face(face).indices().find(|corner| {
            let vertex = mesh.corner_vertex(*corner);
            corners.get(&vertex) == Some(corner)
        });
        let Some(start) = start.or_else(|| corners.values().min().copied()) else {
            continue;
        };
        let ring = ring_from(mesh, topology, corners, start)?;
        let ring = ring.into_iter().filter_map(|corner| {
            let vertex = vertices[mesh.corner_vertex(corner) as usize]?;
            Some((vertex, Mix::copy(corner)))
        });
        builder.face(ring, Mix::copy(face));
    }
    Ok(builder.finish())
}

/// The corners around each group of faces, by vertex. Those of the edges that go are left out.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `removed` - Whether each edge goes.
/// * `group` - The group of each face.
///
/// # Errors
///
/// Fails if a group goes twice through the same vertex.
fn corners_around(
    mesh: &EditMesh,
    topology: &Topology,
    removed: &[bool],
    group: &[u32],
) -> Result<HashMap<u32, HashMap<u32, u32>>, OperationError> {
    let mut around: HashMap<u32, HashMap<u32, u32>> = HashMap::new();
    for corner in 0..mesh.count(Domain::Corner) as u32 {
        let group = group[topology.corner_face(corner) as usize];
        if !removed[mesh.corner_edge(corner) as usize] {
            let corners = around.entry(group).or_default();
            if corners.insert(mesh.corner_vertex(corner), corner).is_some() {
                return Err(has_hole());
            }
        }
    }
    Ok(around)
}

/// The corners around a group of faces, in order.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `corners` - The corners, by vertex.
/// * `start` - The first one.
///
/// # Errors
///
/// Fails if they do not all make a single ring.
fn ring_from(
    mesh: &EditMesh,
    topology: &Topology,
    corners: &HashMap<u32, u32>,
    start: u32,
) -> Result<Vec<u32>, OperationError> {
    let mut ring = vec![start];
    loop {
        let last = ring[ring.len() - 1];
        let end = mesh.corner_vertex(topology.next(last));
        let next = *corners.get(&end).ok_or_else(has_hole)?;
        if next == start {
            break;
        }
        ring.push(next);
    }
    match ring.len() == corners.len() {
        true => Ok(ring),
        false => Err(has_hole()),
    }
}

/// The ends of an edge once the vertices that are gone do not cut it anymore. `None` if nothing
/// is left of its line.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edge` - The edge.
/// * `removed` - Whether each edge goes.
/// * `is_gone` - Whether each vertex goes.
fn straightened(
    mesh: &EditMesh,
    topology: &Topology,
    edge: u32,
    removed: &[bool],
    is_gone: &[bool],
) -> Option<[u32; 2]> {
    let [first, second] = mesh.edges()[edge as usize];
    let end = |mut before: u32, mut end: u32| {
        let start = before;
        while is_gone[end as usize] {
            let edges = topology.vertex_edges(end).iter();
            let mut others = edges
                .filter(|edge| !removed[**edge as usize])
                .map(|edge| mesh.edges()[*edge as usize])
                .map(|[a, b]| if a == end { b } else { a });
            let next = others.find(|other| *other != before)?;
            (before, end) = (end, next);
            if before == start {
                return None;
            }
        }
        Some(end)
    };
    Some([end(second, first)?, end(first, second)?])
}

fn has_hole() -> OperationError {
    OperationError::new("the new face would have a hole")
}
