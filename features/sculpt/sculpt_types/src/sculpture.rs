use crate::MeshColors;
use edit_mesh_types::{AttributeValue, Domain, EditMesh, Topology, names};
use glam::{Vec3, Vec4};

/// What a change of a whole sculpture is made from.
pub struct SculptInput<'a> {
    pub mesh: &'a EditMesh,
    pub topology: &'a Topology,
    /// How much each vertex is kept from being sculpted now, from 0 to 1.
    pub mask: &'a [f32],
    /// The group of each face. Those of 0 are in none.
    pub groups: &'a [i32],
    /// Whether each face is put away.
    pub hidden: &'a [bool],
    /// The face that the user points at.
    pub face: Option<u32>,
    /// The color that the user paints with, that hides all that is below. See [`names::COLOR`].
    pub color: Vec4,
    /// How far from a color another one can be to count as the same, from 0 to 1.
    pub tolerance: f32,
    /// Another one gives another chance.
    pub seed: u32,
    /// How thick what is copied into another object is.
    pub thickness: f32,
}

/// What a sculpture becomes.
#[derive(Clone, Debug, PartialEq)]
pub enum SculptEdit {
    /// How much each vertex is kept from being sculpted, from 0 to 1. Those that are put away stay as they are.
    Mask(Vec<f32>),
    /// The group of each face, or 0 for none. It also changes those that are put away.
    Groups(Vec<i32>),
    /// Whether each face is put away.
    Hidden(Vec<bool>),
    /// Where each vertex is.
    Places(Vec<Vec3>),
    /// The colors over the material. What has them stays the same.
    Colors(MeshColors),
    /// Another mesh.
    Mesh(Box<EditMesh>),
    /// Another object at the same place.
    Split {
        /// What stays in the mesh. `None` if it does not change.
        rest: Option<Box<EditMesh>>,
        object: Box<EditMesh>,
    },
}

impl SculptInput<'_> {
    /// The vertices at the other end of the edges of a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn neighbors(&self, vertex: u32) -> impl Iterator<Item = u32> + '_ {
        neighbors(self.mesh, self.topology, vertex)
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

    /// The faces that share a vertex with a face, itself too. One can be there several times.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    pub fn faces_around(&self, face: u32) -> impl Iterator<Item = u32> + '_ {
        let vertices = self.mesh.face(face).vertices();
        vertices.flat_map(|vertex| self.topology.vertex_faces(vertex))
    }

    /// The mean of the mask on a face.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    pub fn face_mask(&self, face: u32) -> f32 {
        let face = self.mesh.face(face);
        let count = face.len() as f32;
        let values = face.vertices().map(|vertex| self.mask[vertex as usize]);
        values.sum::<f32>() / count
    }

    /// How much each vertex can move, from 0 to 1. What is put away does not.
    ///
    /// # Arguments
    ///
    /// * `group` - The only group of faces that moves. `None` for all of them, with what has no face.
    pub fn free(&self, group: Option<i32>) -> Vec<f32> {
        let is_away = self.mesh.values::<bool>(Domain::Vertex, names::HIDDEN);
        let counts = |face: u32| {
            let is_in = group.is_none_or(|group| self.groups[face as usize] == group);
            is_in && !self.hidden[face as usize]
        };
        let free = (0..).zip(self.mask).map(|(vertex, mask)| {
            let mut faces = self.topology.vertex_faces(vertex).peekable();
            let is_in = match faces.peek() {
                Some(_) => faces.any(counts),
                None => group.is_none() && !is_away.is_some_and(|it| it[vertex as usize]),
            };
            if is_in { 1.0 - mask } else { 0.0 }
        });
        free.collect()
    }

    /// The group that the user points at. `None` if they point at nothing.
    pub fn pointed_group(&self) -> Option<i32> {
        self.face.map(|face| self.groups[face as usize])
    }

    /// The middle of a face.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    pub fn center(&self, face: u32) -> Vec3 {
        self.mesh.face_center(face)
    }
}

/// Whether two versions of a mesh are the same sculpture: they have their vertices at the same places, with the same mask,
/// the same groups and the same faces.
///
/// # Arguments
///
/// * `a` - A version.
/// * `b` - The other one.
pub fn is_same_sculpture(a: &EditMesh, b: &EditMesh) -> bool {
    a.positions() == b.positions()
        && is_same::<f32>(a, b, Domain::Vertex, names::MASK)
        && is_same::<i32>(a, b, Domain::Face, names::GROUP)
        && is_same::<Vec4>(a, b, Domain::Vertex, names::COLOR)
        && is_same::<Vec4>(a, b, Domain::Corner, names::COLOR)
        && has_same_faces(a, b)
}

/// Whether two meshes have the same edges and the same faces, by the numbers of their vertices.
///
/// # Arguments
///
/// * `a` - A mesh.
/// * `b` - The other one.
fn has_same_faces(a: &EditMesh, b: &EditMesh) -> bool {
    let mut faces = a.faces().zip(b.faces());
    a.edges() == b.edges()
        && a.count(Domain::Face) == b.count(Domain::Face)
        && faces.all(|(a, b)| a.vertices().eq(b.vertices()))
}

/// Whether two versions of a mesh have the same elements put away.
///
/// # Arguments
///
/// * `a` - A version.
/// * `b` - The other one.
pub fn is_same_view(a: &EditMesh, b: &EditMesh) -> bool {
    let mut domains = [Domain::Vertex, Domain::Edge, Domain::Face].into_iter();
    domains.all(|domain| is_same::<bool>(a, b, domain, names::HIDDEN))
}

/// The vertices at the other end of the edges of a vertex.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each element of the mesh.
/// * `vertex` - The vertex.
pub(crate) fn neighbors<'a>(
    mesh: &'a EditMesh,
    topology: &'a Topology,
    vertex: u32,
) -> impl Iterator<Item = u32> + 'a {
    let edges = topology.vertex_edges(vertex).iter();
    edges.map(move |edge| {
        let [a, b] = mesh.edges()[*edge as usize];
        if a == vertex { b } else { a }
    })
}

/// Whether two versions of a mesh have the same values, when having none is the same as having only zeros.
///
/// # Arguments
///
/// * `a` - A version.
/// * `b` - The other one.
/// * `domain` - What has the values.
/// * `name` - The one of the values.
fn is_same<T: AttributeValue + PartialEq>(
    a: &EditMesh,
    b: &EditMesh,
    domain: Domain,
    name: &str,
) -> bool {
    let [a, b] = [a, b].map(|mesh| mesh.values::<T>(domain, name));
    match (a, b) {
        (Some(a), Some(b)) => a == b,
        (Some(own), None) | (None, Some(own)) => own.iter().all(|it| *it == T::default()),
        (None, None) => true,
    }
}
