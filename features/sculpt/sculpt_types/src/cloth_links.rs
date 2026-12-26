use crate::sculpture::neighbors;
use edit_mesh_types::{EditMesh, Topology};
use glam::Vec3;

/// How much a fold gets flat again each time, from 0 to 1. The edges always get their whole length back.
const STIFFNESS: f32 = 0.6;

/// The most neighbors for which a vertex keeps them apart from each other. A pole would have too many links.
const MOST_NEIGHBORS: usize = 12;

/// What keeps a vertex as far from another one as it was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Link {
    /// The other vertex.
    pub to: u32,
    pub length: f32,
    /// How much of its length it gets back each time, from 0 to 1.
    pub strength: f32,
}

/// The links of a vertex: its edges, then what keeps it apart from those beside its neighbors, for the cloth not to fold
/// too sharply.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each element of it.
/// * `places` - Where the vertices are when nothing pulls them.
/// * `vertex` - The vertex.
pub(crate) fn links_of(
    mesh: &EditMesh,
    topology: &Topology,
    places: &[Vec3],
    vertex: u32,
) -> Vec<Link> {
    let near: Vec<_> = neighbors(mesh, topology, vertex).collect();
    let few = |middle: &&u32| topology.vertex_edges(**middle).len() <= MOST_NEIGHBORS;
    let middles = near.iter().filter(few);
    let mut beyond: Vec<_> = middles
        .flat_map(|middle| neighbors(mesh, topology, *middle))
        .filter(|other| *other != vertex && !near.contains(other))
        .collect();
    beyond.sort_unstable();
    beyond.dedup();
    let link = |strength: f32| {
        move |other: &u32| Link {
            to: *other,
            length: places[vertex as usize].distance(places[*other as usize]),
            strength,
        }
    };
    let links = near.iter().map(link(1.0));
    let links = links.chain(beyond.iter().map(link(STIFFNESS)));
    links.filter(|link| link.length.is_finite()).collect()
}
