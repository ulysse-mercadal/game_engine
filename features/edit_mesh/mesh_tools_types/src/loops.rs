//! Lines of edges that go on from one of them.

use edit_mesh_types::{Domain, EditMesh, Topology};

/// The edge that goes on straight from this one, after one of its ends. It crosses vertices that
/// have four edges, follows the border of the mesh, and goes along lines that have no faces.
///
/// # Arguments
///
/// * `topology` - The topology of the mesh.
/// * `edge` - The edge to start from.
/// * `vertex` - The end of `edge` to cross.
///
/// # Panics
///
/// Panics if the mesh does not have this edge or this vertex.
pub fn next_in_loop(topology: &Topology, edge: u32, vertex: u32) -> Option<u32> {
    let sides = |edge: u32| topology.edge_corners(edge).len();
    let around = topology.vertex_edges(vertex).iter().copied();
    let others = around.clone().filter(|it| *it != edge);
    match sides(edge) {
        0 if around.clone().all(|edge| sides(edge) == 0) => return only(others),
        1 => return only(others.filter(|it| sides(*it) == 1)),
        _ => {}
    }
    if around.len() != 4 || around.clone().any(|edge| sides(edge) != 2) {
        return None;
    }
    let faces = || topology.edge_faces(edge);
    let shares_face = |other: u32| {
        topology
            .edge_faces(other)
            .any(|it| faces().any(|face| it == face))
    };
    only(others.filter(|it| !shares_face(*it)))
}

/// The line of edges that goes on straight from this one. It crosses vertices that have four
/// edges, or follows the border of the mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edge` - The edge to start from. It comes first.
///
/// # Panics
///
/// Panics if the mesh does not have this edge.
pub fn edge_loop(mesh: &EditMesh, topology: &Topology, edge: u32) -> Vec<u32> {
    let mut found = vec![edge];
    for mut vertex in mesh.edges()[edge as usize] {
        let mut last = edge;
        while let Some(edge) = next_in_loop(topology, last, vertex) {
            if found.contains(&edge) {
                break;
            }
            found.push(edge);
            let [a, b] = mesh.edges()[edge as usize];
            vertex = if a == vertex { b } else { a };
            last = edge;
        }
    }
    found
}

/// The edges on the other side of faces with four sides, from one face to the next.
/// After the first edge come its neighbors on each side, so the list does not follow
/// the order of the ring. Each one comes with whether it goes the other way than the
/// first.
///
/// The two opposite sides of a face both go around it, so edges that both start with
/// their side, or both end with it, go opposite ways.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edge` - The edge to start from. It comes first.
///
/// # Panics
///
/// Panics if the mesh does not have this edge.
pub fn edge_ring(mesh: &EditMesh, topology: &Topology, edge: u32) -> Vec<(u32, bool)> {
    let mut is_known = vec![false; mesh.count(Domain::Edge)];
    is_known[edge as usize] = true;
    let mut found = vec![(edge, false)];
    let mut waiting = vec![(edge, false)];
    while let Some((edge, is_flipped)) = waiting.pop() {
        for corner in topology.edge_corners(edge) {
            if mesh.face(topology.corner_face(*corner)).len() != 4 {
                continue;
            }
            let across = topology.next(topology.next(*corner));
            let other = mesh.corner_edge(across);
            if std::mem::replace(&mut is_known[other as usize], true) {
                continue;
            }
            let starts = |corner| {
                mesh.edges()[mesh.corner_edge(corner) as usize][0] == mesh.corner_vertex(corner)
            };
            let is_flipped = is_flipped != (starts(*corner) == starts(across));
            found.push((other, is_flipped));
            waiting.push((other, is_flipped));
        }
    }
    found
}

/// The item, if there is exactly one.
///
/// # Arguments
///
/// * `items` - The items.
fn only(mut items: impl Iterator<Item = u32>) -> Option<u32> {
    let first = items.next()?;
    items.next().is_none().then_some(first)
}
