use crate::mesh::Corner;
use crate::normals::ChosenNormals;
use crate::relief::Taken;
use crate::{Attribute, Domain, EditMesh, Mix};
use glam::{Mat3, Vec3};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::{Arc, OnceLock};

/// Makes a mesh from another one. Each new element tells which old ones it is made from, and
/// gets its attributes and its weights from them.
///
/// ```
/// use edit_mesh_types::{EditMesh, MeshBuilder, Mix};
/// use glam::Vec3;
///
/// /// The mesh with another copy of it, one meter higher.
/// fn twice(mesh: &EditMesh) -> EditMesh {
///     let mut builder = MeshBuilder::new(mesh);
///     for height in [0.0, 1.0] {
///         builder.copy_all(|position| position + Vec3::Y * height);
///     }
///     builder.finish()
/// }
/// ```
pub struct MeshBuilder<'a> {
    /// The faces that go somewhere else than those that they come from, with how they turn.
    turns: HashMap<u32, Mat3>,
    source: &'a EditMesh,
    /// The directions that were chosen in the source, once they are needed.
    normals: Arc<OnceLock<Option<ChosenNormals>>>,
    positions: Vec<Vec3>,
    ends: Vec<[u32; 2]>,
    face_ends: Vec<u32>,
    sides: Vec<Corner>,
    vertices: Vec<Mix>,
    edges: Vec<Mix>,
    faces: Vec<Mix>,
    corners: Vec<Mix>,
    /// By the numbers of both ends.
    edge_of: HashMap<u64, u32, BuildHasherDefault<EndsHasher>>,
}

/// Mixes the ends of an edge. The usual one also resists to numbers that are chosen to be slow,
/// which takes most of the time that a large mesh needs.
#[derive(Default)]
struct EndsHasher(u64);

impl Hasher for EndsHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|byte| self.write_u64((*byte).into()));
    }

    fn write_u64(&mut self, ends: u64) {
        let mixed = (self.0 ^ ends).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = mixed ^ (mixed >> 32);
    }
}

impl<'a> MeshBuilder<'a> {
    /// Starts empty.
    ///
    /// # Arguments
    ///
    /// * `source` - The mesh that the new one is made from.
    pub fn new(source: &'a EditMesh) -> Self {
        let edges =
            HashMap::with_capacity_and_hasher(source.count(Domain::Edge), Default::default());
        Self {
            edge_of: edges,
            ..Self::empty(source, Arc::default())
        }
    }

    /// Starts another mesh made from the same source, also empty. What takes long to find in the source is only computed
    /// once for both, which is faster to make many small meshes.
    pub fn another(&self) -> Self {
        Self::empty(self.source, self.normals.clone())
    }

    /// Starts empty, without any room for what comes.
    ///
    /// # Arguments
    ///
    /// * `source` - The mesh that the new one is made from.
    /// * `normals` - The directions that were chosen in it, once they are needed.
    fn empty(source: &'a EditMesh, normals: Arc<OnceLock<Option<ChosenNormals>>>) -> Self {
        Self {
            turns: HashMap::new(),
            source,
            normals,
            positions: Vec::new(),
            ends: Vec::new(),
            face_ends: Vec::new(),
            sides: Vec::new(),
            vertices: Vec::new(),
            edges: Vec::new(),
            faces: Vec::new(),
            corners: Vec::new(),
            edge_of: HashMap::default(),
        }
    }

    /// The mesh that the new one is made from.
    pub fn source(&self) -> &'a EditMesh {
        self.source
    }

    /// Adds a vertex, and returns its number.
    ///
    /// # Arguments
    ///
    /// * `position` - Where it is.
    /// * `from` - The vertices of the source that its values are made from.
    pub fn vertex(&mut self, position: Vec3, from: Mix) -> u32 {
        self.positions.push(position);
        self.vertices.push(from);
        self.positions.len() as u32 - 1
    }

    /// Adds the same vertex as in the source, and returns its new number.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex in the source.
    ///
    /// # Panics
    ///
    /// Panics if the source does not have this vertex.
    pub fn copy_vertex(&mut self, vertex: u32) -> u32 {
        self.vertex(self.source.position(vertex), Mix::copy(vertex))
    }

    /// Where a new vertex is.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The new vertex.
    ///
    /// # Panics
    ///
    /// Panics if no such vertex was added.
    pub fn position(&self, vertex: u32) -> Vec3 {
        self.positions[vertex as usize]
    }

    /// Moves a new vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The new vertex.
    /// * `position` - Where it goes.
    ///
    /// # Panics
    ///
    /// Panics if no such vertex was added.
    pub fn set_position(&mut self, vertex: u32, position: Vec3) {
        self.positions[vertex as usize] = position;
    }

    /// How many vertices there are now.
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    /// What a new vertex is made from.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The new vertex.
    ///
    /// # Panics
    ///
    /// Panics if no such vertex was added.
    pub fn vertex_source(&self, vertex: u32) -> &Mix {
        &self.vertices[vertex as usize]
    }

    /// Adds the edge between two vertices, or finds it if it is there, and returns its
    /// number. `None` if both are the same vertex.
    ///
    /// # Arguments
    ///
    /// * `a` - The new vertex at one end.
    /// * `b` - The new vertex at the other end.
    /// * `from` - The edges of the source that its values are made from. It only counts if the edge had none before.
    pub fn edge(&mut self, [a, b]: [u32; 2], from: Mix) -> Option<u32> {
        if a == b {
            return None;
        }
        let ends = [a.min(b), a.max(b)];
        let key = u64::from(ends[0]) << 32 | u64::from(ends[1]);
        let next = self.ends.len() as u32;
        let edge = *self.edge_of.entry(key).or_insert(next);
        if edge == next {
            self.ends.push(ends);
            self.edges.push(from);
        } else if self.edges[edge as usize] == Mix::nothing() {
            self.edges[edge as usize] = from;
        }
        Some(edge)
    }

    /// Adds a face and returns its number. Its edges are added if they are missing.
    ///
    /// Vertices that follow each other are merged if they are the same. Nothing is
    /// added and it returns `None` if less than three are left, or if the face touches
    /// itself.
    ///
    /// # Arguments
    ///
    /// * `corners` - The new vertices around it, each with the corners of the source that it is made from.
    /// * `from` - The faces of the source that its values are made from.
    pub fn face(
        &mut self,
        corners: impl IntoIterator<Item = (u32, Mix)>,
        from: Mix,
    ) -> Option<u32> {
        let mut corners: Vec<_> = corners.into_iter().collect();
        corners.dedup_by_key(|(vertex, _)| *vertex);
        while corners.len() > 1 && corners[0].0 == corners[corners.len() - 1].0 {
            corners.pop();
        }
        if corners.len() < 3 || has_twice(&corners) {
            return None;
        }
        let vertices: Vec<_> = corners.iter().map(|(vertex, _)| *vertex).collect();
        for (index, (vertex, mix)) in corners.into_iter().enumerate() {
            let next = vertices[(index + 1) % vertices.len()];
            let edge = self.edge([vertex, next], Mix::nothing())?;
            self.sides.push(Corner { vertex, edge });
            self.corners.push(mix);
        }
        self.face_ends.push(self.sides.len() as u32);
        self.faces.push(from);
        Some(self.face_ends.len() as u32 - 1)
    }

    /// Adds the same face as in the source on other vertices, with its edges, and
    /// returns its new number. `None` if it touches itself or has less than three
    /// vertices left: its edges are still added.
    ///
    /// # Arguments
    ///
    /// * `face` - The face in the source.
    /// * `vertex` - Gives the new vertex for each vertex of the source.
    ///
    /// # Panics
    ///
    /// Panics if the source does not have this face.
    pub fn copy_face(&mut self, face: u32, vertex: impl Fn(u32) -> u32) -> Option<u32> {
        let old = self.source.face(face);
        for edge in old.edges() {
            let ends = self.source.edges()[edge as usize];
            self.edge(ends.map(&vertex), Mix::copy(edge));
        }
        let corners = old.vertices().zip(old.indices());
        let corners = corners.map(|(old, corner)| (vertex(old), Mix::copy(corner)));
        self.face(corners, Mix::copy(face))
    }

    /// Makes the directions that light sees on a new face follow the way that it was turned. They are
    /// those of the source without it, and the other ones if the corners are in the opposite order.
    ///
    /// # Arguments
    ///
    /// * `face` - The new face.
    /// * `turn` - What turned, stretched or reflected the places of the vertices.
    pub fn turn_normals(&mut self, face: u32, turn: Mat3) {
        self.turns.insert(face, turn);
    }

    /// Copies the whole source, and returns the first new vertex: the others follow it in the
    /// same order.
    ///
    /// # Arguments
    ///
    /// * `place` - Gives the new position of each vertex from the one in the source.
    pub fn copy_all(&mut self, place: impl Fn(Vec3) -> Vec3) -> u32 {
        let first = self.positions.len() as u32;
        for (vertex, position) in self.source.positions().iter().enumerate() {
            self.vertex(place(*position), Mix::copy(vertex as u32));
        }
        for (edge, ends) in self.source.edges().iter().enumerate() {
            self.edge(ends.map(|vertex| first + vertex), Mix::copy(edge as u32));
        }
        for face in 0..self.source.count(Domain::Face) as u32 {
            self.copy_face(face, |vertex| first + vertex);
        }
        first
    }

    /// How many faces were added.
    pub fn face_count(&self) -> usize {
        self.faces.len()
    }

    /// Where the details over each corner come from. They only stay on the faces that keep all their corners.
    fn taken_corners(&self) -> Vec<Taken> {
        let mut first = 0;
        let mut taken = Vec::with_capacity(self.corners.len());
        for (face, end) in (0..).zip(&self.face_ends) {
            let corners = &self.corners[first..*end as usize];
            let sources: Option<Vec<_>> = corners.iter().map(Mix::copied).collect();
            let sources = sources.filter(|sources| self.is_whole_face(sources));
            let turn = self.turns.get(&face);
            let is_mirrored = turn.is_some_and(|turn| turn.determinant() < 0.0);
            let is_turned = sources.as_ref().is_some_and(|it| self.is_turned(it));
            taken.extend((0..corners.len()).map(|index| Taken {
                corner: sources.as_ref().map(|sources| sources[index]),
                is_turned,
                is_inside_out: is_turned != is_mirrored,
            }));
            first = *end as usize;
        }
        taken
    }

    /// Whether some corners are all those of a face of the source.
    ///
    /// # Arguments
    ///
    /// * `corners` - The corners.
    fn is_whole_face(&self, corners: &[u32]) -> bool {
        let Some(first) = corners.iter().min() else {
            return false;
        };
        let ends = &self.source.face_ends;
        let face = ends.partition_point(|end| end <= first);
        let old = self.source.face(face as u32).indices();
        old.len() == corners.len() && corners.iter().all(|corner| old.contains(corner))
    }

    /// Whether the corners of a face are in the other order than in the source.
    ///
    /// # Arguments
    ///
    /// * `corners` - All the corners of the face of the source, as the new one has them.
    fn is_turned(&self, corners: &[u32]) -> bool {
        let first = corners.iter().min().copied().unwrap_or_default();
        let count = corners.len() as u32;
        let next = corners.iter().cycle().skip(1);
        let mut pairs = corners.iter().zip(next);
        pairs.all(|(corner, next)| first + (next + 1 - first) % count == *corner)
    }

    /// The new mesh, with the materials of the source.
    ///
    /// # Panics
    ///
    /// Panics if a new element is made from one that the source does not have, when the
    /// source has attributes for this kind of element.
    pub fn finish(self) -> EditMesh {
        let attributes = self.source.attributes.iter();
        let attributes = attributes.map(|attribute| {
            let mixes = match attribute.domain {
                Domain::Vertex => &self.vertices,
                Domain::Edge => &self.edges,
                Domain::Face => &self.faces,
                Domain::Corner => &self.corners,
            };
            Attribute {
                name: attribute.name.clone(),
                domain: attribute.domain,
                values: Arc::new(attribute.values.mixed(mixes)),
            }
        });
        let relief = self.source.relief.as_ref();
        let relief = relief.map(|relief| relief.taken(&self.taken_corners()));
        let mut mesh = EditMesh {
            relief,
            attributes: attributes.collect(),
            weights: Arc::new(self.source.weights.mixed(&self.vertices)),
            positions: Arc::new(self.positions),
            edges: Arc::new(self.ends),
            face_ends: Arc::new(self.face_ends),
            corners: Arc::new(self.sides),
            materials: self.source.materials.clone(),
            drawn_uv: self.source.drawn_uv.clone(),
        };
        mesh.take_normals(
            self.source,
            &self.normals,
            &self.corners,
            &self.faces,
            &self.turns,
        );
        mesh
    }
}

/// Whether a vertex is there twice. Faces have few sides, for which looking at each
/// pair is faster than sorting them.
///
/// # Arguments
///
/// * `corners` - The vertices around a face.
fn has_twice(corners: &[(u32, Mix)]) -> bool {
    if corners.len() <= 16 {
        let mut others = corners.iter().enumerate();
        return others
            .any(|(index, (vertex, _))| corners[..index].iter().any(|(other, _)| other == vertex));
    }
    let mut vertices: Vec<_> = corners.iter().map(|(vertex, _)| *vertex).collect();
    vertices.sort_unstable();
    vertices.windows(2).any(|pair| pair[0] == pair[1])
}
