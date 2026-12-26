use crate::groups;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use std::collections::BTreeMap;

/// Takes the faces of a mesh apart along some edges. Nothing opens at the end of a line that stops in the
/// middle of a surface.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `is_cut` - Whether to cut each edge.
///
/// # Panics
///
/// Panics if `is_cut` is not as long as the list of edges.
pub fn cut_edges(mesh: &EditMesh, is_cut: &[bool]) -> EditMesh {
    let topology = Topology::new(mesh);
    let mut builder = MeshBuilder::new(mesh);
    for vertex in 0..mesh.count(Domain::Vertex) as u32 {
        builder.copy_vertex(vertex);
    }
    let corners = corners(&mut builder, &sides(mesh, &topology, is_cut));
    let vertex = |corner: u32| corners[corner as usize];
    for (edge, ends) in (0..).zip(mesh.edges()) {
        let around = topology.edge_corners(edge);
        for corner in around {
            let ends = [*corner, topology.next(*corner)].map(vertex);
            builder.edge(ends, Mix::copy(edge));
        }
        if around.is_empty() {
            builder.edge(*ends, Mix::copy(edge));
        }
    }
    for (index, face) in (0..).zip(mesh.faces()) {
        let corners = face.indices();
        let corners = corners.map(|corner| (vertex(corner), Mix::copy(corner)));
        builder.face(corners, Mix::copy(index));
    }
    builder.finish()
}

/// For each corner, the side of its vertex that it is on. Those of faces that stay linked by an edge are on
/// the same one.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - Its topology.
/// * `is_cut` - Whether each edge is cut.
fn sides(mesh: &EditMesh, topology: &Topology, is_cut: &[bool]) -> Vec<u32> {
    let edges = (0..mesh.count(Domain::Edge) as u32).filter(|edge| !is_cut[*edge as usize]);
    let links = edges.flat_map(|edge| {
        let start = mesh.edges()[edge as usize][0];
        let ends = topology.edge_corners(edge).iter().map(move |corner| {
            let ends = [*corner, topology.next(*corner)];
            match mesh.corner_vertex(*corner) == start {
                true => ends,
                false => [ends[1], ends[0]],
            }
        });
        let ends: Vec<_> = ends.collect();
        let pairs = ends.windows(2);
        let links = pairs.flat_map(|pair| [0, 1].map(|end| [pair[0][end], pair[1][end]]));
        links.collect::<Vec<_>>()
    });
    groups(mesh.count(Domain::Corner), links)
}

/// Gives a vertex to each corner. The first side of a vertex keeps it, and the others get a copy.
///
/// # Arguments
///
/// * `builder` - Where to add them. It has those of the mesh.
/// * `sides` - The side of each corner.
fn corners(builder: &mut MeshBuilder, sides: &[u32]) -> Vec<u32> {
    let mesh = builder.source();
    let mut first = vec![None; mesh.count(Domain::Vertex)];
    let mut copies = BTreeMap::new();
    let vertices = mesh.corner_vertices().into_iter().zip(sides);
    let vertices = vertices.map(|(vertex, side)| {
        if *first[vertex as usize].get_or_insert(*side) == *side {
            return vertex;
        }
        let copy = || builder.copy_vertex(vertex);
        *copies.entry(*side).or_insert_with(copy)
    });
    vertices.collect()
}
