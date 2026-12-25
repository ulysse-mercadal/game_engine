use edit_mesh_types::{Domain, EditMesh};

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
