//! The cage: points in rows, with an edge between those that follow each other.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use modeling_types::{Operation, OperationError};

/// The most points along an axis.
const MOST: u32 = 32;

/// Makes the straight cage of a modifier `modifier.lattice`, one meter large. It takes the place of the
/// cage that is there.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.make_cage")]
pub struct MakeCage {
    /// How many points it has along X.
    pub columns: u32,
    /// How many points it has along Y.
    pub rows: u32,
    /// How many points it has along Z.
    pub layers: u32,
}

impl Default for MakeCage {
    fn default() -> Self {
        Self {
            columns: 3,
            rows: 3,
            layers: 3,
        }
    }
}

impl Operation for MakeCage {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if mesh.count(Domain::Vertex) > 0 && cage_size(mesh).is_none() {
            return Err(OperationError::new("this mesh is not a cage"));
        }
        let size = [self.columns, self.rows, self.layers];
        let size = size.map(|count| count.clamp(2, MOST));
        let count = size.iter().product::<u32>();
        let points = (0..count).map(|point| rest(size, point)).collect();
        let edges: Vec<_> = links(size).collect();
        EditMesh::new(points, &[], &edges).map_err(|error| OperationError::new(error.to_string()))
    }
}

/// Where a point is before the user moves it.
///
/// # Arguments
///
/// * `size` - How many points the cage has along each axis.
/// * `point` - The number of the point.
pub fn rest(size: [u32; 3], point: u32) -> Vec3 {
    let [columns, rows, _] = size;
    let place = [
        point % columns,
        point / columns % rows,
        point / columns / rows,
    ];
    let along = |axis: usize| place[axis] as f32 / (size[axis] - 1) as f32 - 0.5;
    Vec3::new(along(0), along(1), along(2))
}

/// The points that follow each other.
///
/// # Arguments
///
/// * `size` - How many points the cage has along each axis.
fn links(size: [u32; 3]) -> impl Iterator<Item = [u32; 2]> {
    let steps = [1, size[0], size[0] * size[1]];
    let points = 0..size.iter().product::<u32>();
    points.flat_map(move |point| {
        let axes = (0..3).filter(move |axis| point / steps[*axis] % size[*axis] + 1 < size[*axis]);
        axes.map(move |axis| [point, point + steps[axis]])
    })
}

/// How many points a cage has along each axis. `None` if the mesh is not a cage.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn cage_size(mesh: &EditMesh) -> Option<[u32; 3]> {
    let count = mesh.count(Domain::Vertex) as u32;
    if count < 8 || mesh.count(Domain::Face) > 0 {
        return None;
    }
    let topology = Topology::new(mesh);
    let first = topology.vertex_edges(0).iter();
    let mut next: Vec<_> = first
        .map(|edge| mesh.edges()[*edge as usize].iter().sum())
        .collect();
    next.sort_unstable();
    let [1, columns, layer] = next[..] else {
        return None;
    };
    let size = [columns, layer / columns, count / layer];
    if size.iter().any(|count| *count < 2) || size.iter().product::<u32>() != count {
        return None;
    }
    let mut expected: Vec<_> = links(size).collect();
    let mut edges = mesh.edges().to_vec();
    edges.iter_mut().for_each(|edge| edge.sort_unstable());
    edges.sort_unstable();
    expected.sort_unstable();
    (edges == expected).then_some(size)
}
