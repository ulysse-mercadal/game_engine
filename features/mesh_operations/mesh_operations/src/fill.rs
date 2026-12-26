use crate::common::{across, membership, selected, with_selection};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology, newell_normal};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::Selection;
use modeling_types::{Operation, OperationError};
use std::collections::{HashMap, HashSet};

/// Makes an edge between two vertices, or a face between more.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.fill")]
pub struct Fill;

impl Operation for Fill {
    /// If the selected edges make no closed line, a new face goes through all the
    /// selected vertices, unless a face is already selected: the surface goes through
    /// them already.
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let vertices: Vec<_> = selection.elements(Domain::Vertex).collect();
        let mut builder = MeshBuilder::new(mesh);
        builder.copy_all(|position| position);
        match vertices[..] {
            [_] => return Err(OperationError::new("select at least two vertices")),
            [a, b] => _ = builder.edge([a, b], Mix::nothing()),
            _ => {
                let rings = rings(mesh, &topology, &selection);
                let rings = match rings.is_empty() {
                    true if selection.faces.contains(&true) => Vec::new(),
                    true => vec![around_center(mesh, &selection, &vertices)],
                    false => rings,
                };
                let rings = rings.into_iter();
                let rings = rings.filter(|ring| !is_face(mesh, &topology, ring));
                let faces = rings.map(|ring| {
                    let ring = turned_like_neighbors(mesh, &topology, ring);
                    let corners = ring.into_iter().map(|vertex| {
                        let corner = topology.vertex_corners(vertex).first();
                        (
                            vertex,
                            corner.map_or(Mix::nothing(), |corner| Mix::copy(*corner)),
                        )
                    });
                    builder.face(corners, Mix::nothing())
                });
                if faces.flatten().count() == 0 {
                    return Err(OperationError::new("there is no room for a face"));
                }
            }
        }
        let mesh = builder.finish();
        let is_selected = membership(mesh.count(Domain::Vertex), vertices);
        let selection = Selection::of_vertices(&mesh, |vertex| is_selected[vertex as usize]);
        Ok(with_selection(mesh, &selection))
    }
}

/// The closed lines of selected edges. Edges with a face on both sides are left out:
/// nothing can be filled there. So are lines that do not close, and those with a vertex
/// that has more than two of these edges.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `selection` - What is selected.
pub(crate) fn rings(mesh: &EditMesh, topology: &Topology, selection: &Selection) -> Vec<Vec<u32>> {
    let edges = selection.elements(Domain::Edge);
    let has_room = |edge: &u32| topology.edge_corners(*edge).len() < 2;
    rings_of(mesh, edges.filter(has_room))
}

/// The closed lines of some edges. Those that do not close are left out, and those with a vertex that
/// has more than two of these edges.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `edges` - The edges.
pub(crate) fn rings_of(mesh: &EditMesh, edges: impl Iterator<Item = u32>) -> Vec<Vec<u32>> {
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for edge in edges {
        let [a, b] = mesh.edges()[edge as usize];
        next.entry(a).or_default().push(b);
        next.entry(b).or_default().push(a);
    }
    let mut starts: Vec<_> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut found = Vec::new();
    for start in starts {
        let mut ring = vec![start];
        while let Some(others) = next.remove(&ring[ring.len() - 1]) {
            let before = ring.len().checked_sub(2).map(|index| ring[index]);
            let [a, b] = others[..] else { break };
            let next = if Some(a) == before { b } else { a };
            if next == start {
                found.push(ring);
                break;
            }
            ring.push(next);
        }
    }
    found
}

/// Whether a face already has these vertices, and no other.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `ring` - The vertices, at least one.
pub(crate) fn is_face(mesh: &EditMesh, topology: &Topology, ring: &[u32]) -> bool {
    let vertices: HashSet<_> = ring.iter().copied().collect();
    topology.vertex_faces(ring[0]).any(|face| {
        let face = mesh.face(face);
        face.len() == vertices.len() && face.vertices().all(|vertex| vertices.contains(&vertex))
    })
}

/// Vertices that no line links, in the order that they have around their middle.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected. Its middle is the one of the vertices.
/// * `vertices` - The vertices.
fn around_center(mesh: &EditMesh, selection: &Selection, vertices: &[u32]) -> Vec<u32> {
    let center = selection.center(mesh);
    let places: Vec<_> = vertices
        .iter()
        .map(|vertex| mesh.position(*vertex) - center)
        .collect();
    let longest = |vectors: &mut dyn Iterator<Item = Vec3>| {
        let longest = vectors.max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
        longest.unwrap_or_default()
    };
    let farthest = longest(&mut places.iter().copied());
    let normal = longest(&mut places.iter().map(|place| farthest.cross(*place)));
    let normal = normal.normalize_or(Vec3::Y);
    let [right, up] = across(normal);
    let angle = |vertex: &u32| {
        let place = mesh.position(*vertex) - center;
        place.dot(up).atan2(place.dot(right))
    };
    let mut vertices = vertices.to_vec();
    vertices.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
    vertices
}

/// Turns a new face like those around it, and returns its vertices in the right order:
/// it goes along each edge in the other way than the face that is there.
///
/// Without a neighbor, or if as many of them ask for each way, the sum of the
/// coordinates of its normal is not below zero. A flat face then looks up.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `ring` - The vertices around the new face.
pub(crate) fn turned_like_neighbors(
    mesh: &EditMesh,
    topology: &Topology,
    mut ring: Vec<u32>,
) -> Vec<u32> {
    let sides = ring.iter().zip(ring.iter().cycle().skip(1));
    let votes = sides.map(|(a, b)| {
        let corners = topology.vertex_corners(*a).iter();
        let goes_same = |corner: &&u32| mesh.corner_vertex(topology.next(**corner)) == *b;
        let comes_back = |corner: &&u32| mesh.corner_vertex(topology.previous(**corner)) == *b;
        let same = corners.clone().filter(goes_same).count() as i32;
        corners.filter(comes_back).count() as i32 - same
    });
    let votes: i32 = votes.sum();
    let points: Vec<_> = ring.iter().map(|vertex| mesh.position(*vertex)).collect();
    let normal = newell_normal(points.iter().copied());
    let looks_down = normal.to_array().into_iter().rev().sum::<f32>() < 0.0;
    if votes < 0 || (votes == 0 && looks_down) {
        ring.reverse();
    }
    ring
}
