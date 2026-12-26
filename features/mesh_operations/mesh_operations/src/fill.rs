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

/// Links two lines of edges by faces, like the two ends of a tunnel.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.bridge")]
pub struct Bridge {
    /// Turns one of the lines by this many vertices.
    pub twist: i32,
}

impl Operation for Bridge {
    /// The selected faces, at the ends of the tunnel, are removed.
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let mut open = mesh.clone();
        if selection.faces.contains(&true) {
            open = mesh_tools_types::keep_faces(mesh, |face| !selection.faces[face as usize]);
        }
        let (mesh, topology, selection) = match selection.faces.contains(&true) {
            true => {
                let selection = Selection::of(&open);
                let topology = Topology::new(&open);
                (&open, topology, selection)
            }
            false => (mesh, topology, selection),
        };
        let rings = rings(mesh, &topology, &selection);
        let [first, second] = &rings[..] else {
            return Err(OperationError::new("select two closed lines of edges"));
        };
        if first.len() != second.len() {
            return Err(OperationError::new("both lines need as many vertices"));
        }
        let first = turned_like_neighbors(mesh, &topology, first.clone());
        let second = self.facing(mesh, &first, second);
        let mut builder = MeshBuilder::new(mesh);
        builder.copy_all(|position| position);
        let corner = |vertex: u32| {
            let corner = topology.vertex_corners(vertex).first();
            corner.map_or(Mix::nothing(), |corner| Mix::copy(*corner))
        };
        let count = first.len();
        let mut new = Vec::new();
        for side in 0..count {
            let next = (side + 1) % count;
            let ring = [first[side], first[next], second[next], second[side]];
            new.extend(builder.face(ring.map(|it| (it, corner(it))), Mix::nothing()));
        }
        let mesh = builder.finish();
        let selection = Selection::of_faces(&mesh, |face| new.contains(&face));
        Ok(with_selection(mesh, &selection))
    }
}

impl Bridge {
    /// The second line, in the order that makes the shortest links, then turned by
    /// `twist` vertices. The distance between both lines does not count, so that two of
    /// them around the same axis are easy to match.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `first` - The vertices of the first line.
    /// * `second` - The vertices of the second line. There are as many.
    fn facing(&self, mesh: &EditMesh, first: &[u32], second: &[u32]) -> Vec<u32> {
        let count = second.len();
        let mut reversed = second.to_vec();
        reversed.reverse();
        let middle = |ring: &[u32]| {
            let sum: Vec3 = ring.iter().map(|vertex| mesh.position(*vertex)).sum();
            sum / ring.len() as f32
        };
        let moved = middle(first) - middle(second);
        let length = |ring: &[u32], start: usize| {
            let links = first.iter().enumerate().map(|(index, vertex)| {
                let other = mesh.position(ring[(index + start) % count]) + moved;
                mesh.position(*vertex).distance_squared(other)
            });
            links.sum::<f32>()
        };
        let choices = [second, &reversed].into_iter();
        let choices = choices.flat_map(|ring| (0..count).map(move |start| (ring, start)));
        let best = choices.min_by(|a, b| length(a.0, a.1).total_cmp(&length(b.0, b.1)));
        let (ring, start) = best.expect("a line has vertices");
        let start = start + self.twist.rem_euclid(count as i32) as usize;
        (0..count)
            .map(|index| ring[(index + start) % count])
            .collect()
    }
}
