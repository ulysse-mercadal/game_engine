use crate::surface::loose_edges;
use edit_mesh_types::{Attribute, Domain, EditMesh, Mix, names};
use std::collections::{HashMap, HashSet};

/// The edges that the user gave something to, such as the sharp ones or the seams. They are lines that stay.
#[derive(Clone, Debug)]
pub(crate) struct Marks {
    /// The edge of the mesh that each one is a part of, from its ends, the lowest one first.
    edges: HashMap<[u32; 2], u32>,
    /// The ends of all of them. Some can be gone.
    ends: HashSet<u32>,
    /// Whether each edge of the mesh is sharp. Empty if none is.
    is_sharp: Vec<bool>,
}

impl Marks {
    /// The ones of a mesh. The edges without a face are left out.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn new(mesh: &EditMesh) -> Self {
        let is_for_user = |it: &&Attribute| !it.name.starts_with(names::FOR_TOOLS);
        let all = mesh.attributes().iter();
        let all = all
            .filter(|it| it.domain == Domain::Edge)
            .filter(is_for_user);
        let all: Vec<_> = all.map(|it| &it.values).collect();
        let edges = (0..).zip(mesh.edges()).zip(loose_edges(mesh));
        let edges = edges.filter(|((edge, _), is_loose)| {
            !is_loose && all.iter().any(|values| values.has_value(*edge))
        });
        let edges: HashMap<_, _> = edges
            .map(|((edge, ends), _)| (in_order(*ends), edge))
            .collect();
        let is_sharp = mesh.values::<bool>(Domain::Edge, names::SHARP);
        Self {
            ends: edges.keys().flatten().copied().collect(),
            edges,
            is_sharp: is_sharp.unwrap_or_default().to_vec(),
        }
    }

    /// Whether an edge is one of them.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    pub fn has(&self, ends: [u32; 2]) -> bool {
        !self.edges.is_empty() && self.edges.contains_key(&in_order(ends))
    }

    /// Whether one of them may start at a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn may_reach(&self, vertex: u32) -> bool {
        self.ends.contains(&vertex)
    }

    /// Whether an edge is sharp.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    pub fn is_sharp(&self, ends: [u32; 2]) -> bool {
        let edge = self.edges.get(&in_order(ends));
        edge.is_some_and(|edge| self.is_sharp.get(*edge as usize) == Some(&true))
    }

    /// Follows an edge that is cut in two.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    /// * `new` - The vertex in the middle.
    pub fn cut(&mut self, ends: [u32; 2], new: u32) {
        if let Some(edge) = self.edges.remove(&in_order(ends)) {
            self.ends.insert(new);
            let halves = ends.map(|end| (in_order([end, new]), edge));
            self.edges.extend(halves);
        }
    }

    /// Follows an edge that becomes a single vertex.
    ///
    /// # Arguments
    ///
    /// * `kept` - The end that is left.
    /// * `gone` - The other one.
    /// * `around` - The vertices that an edge links to the one that is gone.
    pub fn merge(&mut self, kept: u32, gone: u32, around: &[u32]) {
        if !self.ends.contains(&gone) {
            return;
        }
        for other in around {
            let edge = self.edges.remove(&in_order([gone, *other]));
            if let Some(edge) = edge.filter(|_| *other != kept) {
                self.ends.insert(kept);
                self.edges.insert(in_order([kept, *other]), edge);
            }
        }
    }

    /// Each of them, with the edge of the mesh that it is a part of. The order is always the same.
    pub fn all(&self) -> Vec<([u32; 2], Mix)> {
        let mut all: Vec<_> = self.edges.iter().collect();
        all.sort_unstable();
        let all = all.into_iter();
        all.map(|(ends, edge)| (*ends, Mix::copy(*edge))).collect()
    }
}

/// The ends of an edge, the lowest one first.
///
/// # Arguments
///
/// * `ends` - The ends.
fn in_order(ends: [u32; 2]) -> [u32; 2] {
    [ends[0].min(ends[1]), ends[0].max(ends[1])]
}
