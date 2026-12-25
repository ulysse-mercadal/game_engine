//! Meshes to try tools on, and what a correct one must have.

use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Vec2, Vec3};

/// From -1 to 1 on each axis.
pub fn cube() -> EditMesh {
    let positions = (0..8).map(|index| {
        let side = |axis: u32| if index >> axis & 1 == 1 { 1.0 } else { -1.0 };
        Vec3::new(side(0), side(1), side(2))
    });
    let faces = [
        vec![0, 2, 3, 1],
        vec![4, 5, 7, 6],
        vec![0, 1, 5, 4],
        vec![2, 6, 7, 3],
        vec![0, 4, 6, 2],
        vec![1, 3, 7, 5],
    ];
    EditMesh::new(positions.collect(), &faces, &[]).unwrap()
}

/// Flat squares, facing up, with texture coordinates that follow the positions.
pub fn grid(size: u32) -> EditMesh {
    let positions =
        (0..=size).flat_map(|z| (0..=size).map(move |x| Vec3::new(x as f32, 0.0, z as f32)));
    let index = |x: u32, z: u32| z * (size + 1) + x;
    let faces = (0..size).flat_map(|z| {
        (0..size).map(move |x| {
            vec![
                index(x, z),
                index(x, z + 1),
                index(x + 1, z + 1),
                index(x + 1, z),
            ]
        })
    });
    let mut mesh = EditMesh::new(positions.collect(), &faces.collect::<Vec<_>>(), &[]).unwrap();
    let uv = (0..mesh.count(Domain::Corner) as u32).map(|corner| {
        let position = mesh.position(mesh.corner_vertex(corner));
        Vec2::new(position.x, position.z)
    });
    let uv: Vec<_> = uv.collect();
    mesh.values_mut(Domain::Corner, names::UV)
        .copy_from_slice(&uv);
    mesh
}

pub fn volume(mesh: &EditMesh) -> f32 {
    let parts = mesh.faces().map(|face| {
        let points: Vec<_> = face
            .vertices()
            .map(|vertex| mesh.position(vertex))
            .collect();
        let sides = points.windows(2).skip(1);
        sides
            .map(|side| points[0].dot(side[0].cross(side[1])))
            .sum::<f32>()
            / 6.0
    });
    parts.sum()
}

/// Every edge has two faces that turn the same way. There may be several parts.
pub fn assert_closed(mesh: &EditMesh) {
    let topology = Topology::new(mesh);
    for edge in 0..mesh.count(Domain::Edge) as u32 {
        let starts = topology.edge_corners(edge).iter();
        let starts: Vec<_> = starts.map(|corner| mesh.corner_vertex(*corner)).collect();
        assert_eq!(
            starts.len(),
            2,
            "the edge {edge} has {} faces",
            starts.len()
        );
        assert_ne!(
            starts[0], starts[1],
            "the faces of the edge {edge} turn the same way"
        );
    }
}

/// It is closed, in a single part without holes through it, like a ball.
pub fn assert_ball(mesh: &EditMesh) {
    assert_closed(mesh);
    let count = |domain| mesh.count(domain) as i32;
    assert_eq!(
        count(Domain::Vertex) - count(Domain::Edge) + count(Domain::Face),
        2
    );
}
