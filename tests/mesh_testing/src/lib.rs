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

/// A sphere with a radius of 1, made of squares, with triangles at both ends.
///
/// # Arguments
///
/// * `rows` - How many rows of faces go from one end to the other, at least 2.
///
/// # Panics
///
/// Panics if there is a single row, because its faces would have only two vertices.
pub fn ball(rows: u32) -> EditMesh {
    let columns = rows * 2;
    let turn = std::f32::consts::PI / rows as f32;
    let around = (1..rows).flat_map(|row| (0..columns).map(move |column| (row, column)));
    let around = around.map(|(row, column)| {
        let (radius, height) = (row as f32 * turn).sin_cos();
        let (z, x) = (column as f32 * turn).sin_cos();
        Vec3::new(radius * x, height, radius * z)
    });
    let positions: Vec<_> = [Vec3::Y, Vec3::NEG_Y].into_iter().chain(around).collect();
    let index = |row: u32, column: u32| match row {
        0 => 0,
        row if row == rows => 1,
        row => 2 + (row - 1) * columns + column % columns,
    };
    let faces = (0..rows).flat_map(|row| {
        (0..columns).map(move |column| {
            let (left, right) = (column, column + 1);
            let mut face = vec![
                index(row, left),
                index(row, right),
                index(row + 1, right),
                index(row + 1, left),
            ];
            face.dedup();
            face
        })
    });
    EditMesh::new(positions, &faces.collect::<Vec<_>>(), &[]).unwrap()
}

/// Flat squares, facing up, with texture coordinates that follow the positions.
///
/// # Arguments
///
/// * `size` - How many squares there are along each side.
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

/// How much space there is in a closed mesh. It is below zero if its faces look inside.
///
/// # Arguments
///
/// * `mesh` - The mesh.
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

/// Checks that every edge has two faces that turn the same way. There may be several
/// parts.
///
/// # Arguments
///
/// * `mesh` - The mesh.
///
/// # Panics
///
/// Panics if it is not so.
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

/// Checks that a mesh is closed, and that its vertices, edges and faces are as many as
/// in a ball. A mesh in several parts can pass too, if one of them has a hole through
/// it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
///
/// # Panics
///
/// Panics if it is not so.
pub fn assert_ball(mesh: &EditMesh) {
    assert_closed(mesh);
    let count = |domain| mesh.count(domain) as i32;
    assert_eq!(
        count(Domain::Vertex) - count(Domain::Edge) + count(Domain::Face),
        2
    );
}
