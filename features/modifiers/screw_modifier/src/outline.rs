use edit_mesh_types::{Domain, EditMesh, Topology};

/// The edges that do not have a face on both sides, each one from the end of the one before it:
/// the faces made from them then turn the same way.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn outline(mesh: &EditMesh) -> Vec<(u32, [u32; 2])> {
    let topology = Topology::new(mesh);
    let is_outside = |edge: u32| topology.edge_corners(edge).len() < 2;
    let mut is_known = vec![false; mesh.count(Domain::Edge)];
    let mut found = Vec::new();
    for first in (0..mesh.count(Domain::Edge) as u32).filter(|edge| is_outside(*edge)) {
        let mut waiting = vec![(first, mesh.edges()[first as usize])];
        while let Some((edge, [start, end])) = waiting.pop() {
            if std::mem::replace(&mut is_known[edge as usize], true) {
                continue;
            }
            found.push((edge, [start, end]));
            let other_end = |edge: u32, vertex| {
                let [a, b] = mesh.edges()[edge as usize];
                if a == vertex { b } else { a }
            };
            let around = |vertex| {
                let edges = topology.vertex_edges(vertex).iter().copied();
                edges.filter(|edge| is_outside(*edge))
            };
            waiting.extend(around(end).map(|edge| (edge, [end, other_end(edge, end)])));
            waiting.extend(around(start).map(|edge| (edge, [other_end(edge, start), start])));
        }
    }
    found
}
