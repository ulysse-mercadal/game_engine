use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix};
use std::collections::BTreeMap;

/// Groups things that are linked two by two. Gives a number to each one, the same for those of
/// a group.
///
/// # Arguments
///
/// * `count` - How many things there are.
/// * `links` - The things that are linked, by number.
///
/// # Panics
///
/// Panics if a link has a number that is not below `count`.
pub fn groups(count: usize, links: impl IntoIterator<Item = [u32; 2]>) -> Vec<u32> {
    /// The lowest number of the group of an item.
    ///
    /// # Arguments
    ///
    /// * `parents` - For each item, another one of its group. The path to the lowest one gets shorter.
    /// * `item` - The item.
    fn root(parents: &mut [u32], mut item: u32) -> u32 {
        while parents[item as usize] != item {
            parents[item as usize] = parents[parents[item as usize] as usize];
            item = parents[item as usize];
        }
        item
    }
    let mut parents: Vec<_> = (0..count as u32).collect();
    for [a, b] in links {
        let [a, b] = [a, b].map(|item| root(&mut parents, item));
        parents[a.max(b) as usize] = a.min(b);
    }
    (0..count as u32)
        .map(|item| root(&mut parents, item))
        .collect()
}

/// For each vertex, the part of the mesh that it belongs to.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn parts(mesh: &EditMesh) -> Vec<u32> {
    groups(mesh.count(Domain::Vertex), mesh.edges().iter().copied())
}

/// The parts of a mesh, each one as a mesh. The one with the lowest number is the first.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `parts` - For each vertex, the number of its part. No edge goes from one to another.
///
/// # Panics
///
/// Panics if `parts` is not as long as the list of vertices.
pub fn split(mesh: &EditMesh, parts: &[u32]) -> Vec<EditMesh> {
    #[derive(Default)]
    struct Part {
        vertices: Vec<u32>,
        edges: Vec<u32>,
        faces: Vec<u32>,
    }
    let mut found = BTreeMap::<u32, Part>::new();
    let part_of = |vertex: u32| parts[vertex as usize];
    (0..mesh.count(Domain::Vertex) as u32)
        .for_each(|it| found.entry(part_of(it)).or_default().vertices.push(it));
    for (edge, [end, _]) in (0..).zip(mesh.edges()) {
        found.entry(part_of(*end)).or_default().edges.push(edge);
    }
    for (index, face) in (0..).zip(mesh.faces()) {
        let vertex = face.vertices().next();
        vertex
            .into_iter()
            .for_each(|it| found.entry(part_of(it)).or_default().faces.push(index));
    }
    let mut places = vec![0; parts.len()];
    let first = MeshBuilder::new(mesh);
    let pieces = found.into_values().map(|part| {
        let mut builder = first.another();
        for vertex in part.vertices {
            places[vertex as usize] = builder.copy_vertex(vertex);
        }
        for edge in part.edges {
            let ends = mesh.edges()[edge as usize].map(|end| places[end as usize]);
            builder.edge(ends, Mix::copy(edge));
        }
        for face in part.faces {
            builder.copy_face(face, |vertex| places[vertex as usize]);
        }
        builder.finish()
    });
    pieces.collect()
}
