use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::{Entity, Resource};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// What a mask is made from.
pub struct MaskInput<'a> {
    pub mesh: &'a EditMesh,
    pub topology: &'a Topology,
    /// How much each vertex is kept from being sculpted now, from 0 to 1.
    pub mask: &'a [f32],
    /// Another one gives another chance.
    pub seed: u32,
}

impl MaskInput<'_> {
    /// The vertices at the other end of the edges of a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn neighbors(&self, vertex: u32) -> impl Iterator<Item = u32> + '_ {
        let edges = self.topology.vertex_edges(vertex).iter();
        edges.map(move |edge| {
            let [a, b] = self.mesh.edges()[*edge as usize];
            if a == vertex { b } else { a }
        })
    }

    /// The mean of the mask around a vertex, or its own value if it has no neighbor.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn around(&self, vertex: u32) -> f32 {
        let values = self.neighbors(vertex).map(|it| self.mask[it as usize]);
        let (sum, count) = values.fold((0.0, 0.0), |(sum, count), it| (sum + it, count + 1.0));
        if count > 0.0 {
            sum / count
        } else {
            self.mask[vertex as usize]
        }
    }
}

/// The mask of a mesh, with a value from 0 to 1 for each vertex.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn mask_of(mesh: &EditMesh) -> Vec<f32> {
    let mask = mesh.values(Domain::Vertex, names::MASK);
    mask.map_or_else(|| vec![0.0; mesh.count(Domain::Vertex)], <[f32]>::to_vec)
}

/// Whether two versions of a mesh have their vertices at the same places, with the same mask.
///
/// # Arguments
///
/// * `a` - A version.
/// * `b` - The other one.
pub fn is_same_sculpture(a: &EditMesh, b: &EditMesh) -> bool {
    a.positions() == b.positions() && is_same_mask(a, b)
}

/// Whether two versions of a mesh have the same mask.
///
/// # Arguments
///
/// * `a` - A version.
/// * `b` - The other one.
fn is_same_mask(a: &EditMesh, b: &EditMesh) -> bool {
    let [a, b] = [a, b].map(|mesh| mesh.values::<f32>(Domain::Vertex, names::MASK));
    match (a, b) {
        (Some(a), Some(b)) => a == b,
        (Some(mask), None) | (None, Some(mask)) => mask.iter().all(|it| *it == 0.0),
        (None, None) => true,
    }
}

/// The mask that a view of the editor shows, for the passes that draw it. It is in the settings of the view.
#[derive(Resource, Clone, Debug)]
#[resource(id = "sculpt.shown_mask")]
pub struct ShownMask {
    pub object: Entity,
    pub meshes: Arc<Vec<DrawnMask>>,
}

/// How many vertices are in a page of a mask.
const PAGE: usize = 4096;

/// The mask of a mesh that is drawn. A copy costs little: it shares all that is not changed later.
#[derive(Clone, Debug)]
pub struct DrawnMask {
    /// The name of the mesh.
    pub name: String,
    /// How much each vertex that is drawn is kept from being sculpted, from 0 to 1.
    pages: Vec<Arc<Page>>,
    edits: u64,
}

/// Values that follow each other.
#[derive(Clone, Debug)]
struct Page {
    values: Vec<f32>,
    /// See [`DrawnMask::edits`].
    edits: u64,
}

impl DrawnMask {
    /// The mask of a mesh that is drawn.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the mesh.
    /// * `values` - One for each vertex that is drawn.
    pub fn new(name: String, values: &[f32]) -> Self {
        let edits = next_edit();
        let page = |values: &[f32]| {
            let values = values.to_vec();
            Arc::new(Page { values, edits })
        };
        Self {
            name,
            pages: values.chunks(PAGE).map(page).collect(),
            edits,
        }
    }

    /// Changes some of the values.
    ///
    /// # Arguments
    ///
    /// * `changes` - The vertices that are drawn, each one with its new value. Those that are not there are left out.
    pub fn change(&mut self, changes: &[(u32, f32)]) {
        self.edits = next_edit();
        for (index, new) in changes {
            let index = *index as usize;
            let page = self.pages.get_mut(index / PAGE).map(Arc::make_mut);
            let Some(page) = page.filter(|page| index % PAGE < page.values.len()) else {
                continue;
            };
            page.values[index % PAGE] = *new;
            page.edits = self.edits;
        }
    }

    /// The last change. It gets larger each time, and no other mask ever has the same.
    pub fn edits(&self) -> u64 {
        self.edits
    }

    /// How many vertices are drawn.
    pub fn count(&self) -> usize {
        self.pages.iter().map(|page| page.values.len()).sum()
    }

    /// What changed after an [edit](Self::edits): the index of a first vertex, with the values from there. 0 gives all of
    /// it.
    ///
    /// # Arguments
    ///
    /// * `edits` - The last change that is already known.
    pub fn changed_since(&self, edits: u64) -> impl Iterator<Item = (usize, &[f32])> {
        let pages = (0..).step_by(PAGE).zip(&self.pages);
        let changed = pages.filter(move |(_, page)| page.edits > edits);
        changed.map(|(start, page)| (start, &page.values[..]))
    }
}

/// A number that nothing else has.
fn next_edit() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}
