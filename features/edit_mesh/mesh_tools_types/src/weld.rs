use crate::rebuild;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, NearPoints};
use glam::Vec3;
use std::collections::BTreeMap;

/// Merges the vertices that are at the same place. Each group goes to the middle of its
/// vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `distance` - How far from each other vertices can be at the same place.
/// * `takes` - Tells whether to look at each vertex.
pub fn weld(mesh: &EditMesh, distance: f32, takes: impl Fn(u32) -> bool) -> EditMesh {
    let mut near = NearPoints::new(distance);
    let mut groups: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (vertex, position) in (0..).zip(mesh.positions()) {
        if !takes(vertex) {
            continue;
        }
        match near.find(*position) {
            Some(first) => groups.entry(first).or_default().push(vertex),
            None => near.insert(*position, vertex),
        }
    }
    let groups = groups.into_iter().map(|(first, mut others)| {
        others.insert(0, first);
        let center = middle(others.iter().map(|vertex| mesh.position(*vertex)));
        (others, center)
    });
    merge(mesh, &groups.collect::<Vec<_>>())
}

/// Makes a single vertex of each group, at the place that comes with it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `groups` - The vertices of each group, with the place where they go.
///
/// # Panics
///
/// Panics if the mesh does not have one of the vertices.
pub fn merge(mesh: &EditMesh, groups: &[(Vec<u32>, Vec3)]) -> EditMesh {
    if groups.is_empty() {
        return mesh.clone();
    }
    let mut group_of = vec![None; mesh.count(Domain::Vertex)];
    for (group, (vertices, _)) in groups.iter().enumerate() {
        for vertex in vertices {
            group_of[*vertex as usize] = Some(group);
        }
    }
    let mut builder = MeshBuilder::new(mesh);
    let mut merged = vec![None; groups.len()];
    let vertices = (0..).zip(&group_of).map(|(vertex, group)| match group {
        None => builder.copy_vertex(vertex),
        Some(group) => *merged[*group].get_or_insert_with(|| {
            let (vertices, place) = &groups[*group];
            builder.vertex(*place, Mix::average(vertices.iter().copied()))
        }),
    });
    let vertices: Vec<_> = vertices.collect();
    let builder = rebuild(builder, |vertex| Some(vertices[vertex as usize]), |_| true);
    builder.finish()
}

/// The middle of some points.
///
/// # Arguments
///
/// * `points` - The points, at least one.
fn middle(points: impl ExactSizeIterator<Item = Vec3>) -> Vec3 {
    let count = points.len() as f32;
    points.sum::<Vec3>() / count
}
