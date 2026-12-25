use crate::{
    Attribute, AttributeValue, Domain, EditMeshError, MeshBuilder, Mix, Values, Weights, names,
};
use glam::{Vec2, Vec3};
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

/// A mesh that can be edited: vertices, edges between them, and faces with three sides or more.
///
/// It is always coherent: every side of a face is an edge, two vertices have at most one edge,
/// and a face has a vertex at most once. To change more than positions and attributes, make
/// another one with a [`MeshBuilder`].
///
/// Copies share what they do not change, so a copy that only changes one attribute is cheap.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EditMesh {
    pub(crate) positions: Arc<Vec<Vec3>>,
    /// The lowest vertex comes first.
    pub(crate) edges: Arc<Vec<[u32; 2]>>,
    /// Where the corners of each face end. They start where those of the face before end.
    pub(crate) face_ends: Arc<Vec<u32>>,
    pub(crate) corners: Arc<Vec<Corner>>,
    pub(crate) attributes: Vec<Attribute>,
    pub(crate) weights: Arc<Weights>,
    pub(crate) materials: Vec<String>,
    pub(crate) drawn_uv: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Corner {
    pub vertex: u32,
    /// Towards the next corner of the face.
    pub edge: u32,
}

/// The corners of a face, counter-clockwise when it is seen from the front.
#[derive(Clone, Copy, Debug)]
pub struct FaceCorners<'a> {
    first: u32,
    corners: &'a [Corner],
}

impl FaceCorners<'_> {
    pub fn len(&self) -> usize {
        self.corners.len()
    }

    pub fn is_empty(&self) -> bool {
        self.corners.is_empty()
    }

    /// Positions of the corners in the mesh, where their attributes are.
    pub fn indices(&self) -> Range<u32> {
        self.first..self.first + self.corners.len() as u32
    }

    pub fn vertices(
        &self,
    ) -> impl ExactSizeIterator<Item = u32> + DoubleEndedIterator + Clone + '_ {
        self.corners.iter().map(|corner| corner.vertex)
    }

    /// The edge of each corner goes to the next one.
    pub fn edges(&self) -> impl ExactSizeIterator<Item = u32> + DoubleEndedIterator + Clone + '_ {
        self.corners.iter().map(|corner| corner.edge)
    }
}

/// How many elements a tool can make. More would fill the memory before the user can change
/// their mind.
pub const LARGEST: usize = 4_000_000;

impl EditMesh {
    /// Edges of faces are created. `loose` has those that no face uses.
    pub fn new(
        positions: Vec<Vec3>,
        faces: &[Vec<u32>],
        loose: &[[u32; 2]],
    ) -> Result<Self, EditMeshError> {
        check_faces(positions.len(), faces)?;
        check_edges(positions.len(), loose)?;
        let mut seen = HashSet::new();
        let mut loose_ends = loose.iter().map(|[a, b]| [a.min(b), a.max(b)]);
        if let Some(twice) = loose_ends.position(|ends| !seen.insert(ends)) {
            return Err(EditMeshError::WrongEdge(twice));
        }
        let nothing = Self::default();
        let mut builder = MeshBuilder::new(&nothing);
        for position in positions {
            builder.vertex(position, Mix::nothing());
        }
        for face in faces {
            let corners = face.iter().map(|vertex| (*vertex, Mix::nothing()));
            builder.face(corners, Mix::nothing());
        }
        for edge in loose {
            builder.edge(*edge, Mix::nothing());
        }
        Ok(builder.finish())
    }

    /// Whether nobody could see the difference: only what the user selected or hid to edit it,
    /// and other values [for tools](names::FOR_TOOLS), may not be the same.
    pub fn looks_like(&self, other: &Self) -> bool {
        self.without_tools().is_same(&other.without_tools())
    }

    /// The same mesh without the values that are only [for tools](names::FOR_TOOLS).
    #[must_use]
    pub fn without_tools(&self) -> Self {
        let attributes = self.attributes.iter();
        let is_seen = |it: &&Attribute| !it.name.starts_with(names::FOR_TOOLS);
        Self {
            attributes: attributes.filter(is_seen).cloned().collect(),
            ..self.clone()
        }
    }

    /// About how much memory it takes besides what it shares with another mesh.
    ///
    /// # Arguments
    ///
    /// * `other` - the one that may share a part of it
    pub(crate) fn bytes_apart(&self, other: &Self) -> usize {
        fn list<T>(one: &Arc<Vec<T>>, other: &Arc<Vec<T>>) -> usize {
            match Arc::ptr_eq(one, other) {
                true => 0,
                false => size_of_val(one.as_slice()),
            }
        }
        let is_shared = |values: &Arc<Values>| {
            let mut others = other.attributes.iter();
            others.any(|other| Arc::ptr_eq(&other.values, values))
        };
        let attributes = self.attributes.iter().map(|it| &it.values);
        let attributes = attributes.filter(|values| !is_shared(values));
        let attributes = attributes.map(|values| values.len() * size_of::<Vec2>());
        let weights = match Arc::ptr_eq(&self.weights, &other.weights) {
            true => 0,
            false => self.weights.bytes(),
        };
        list(&self.positions, &other.positions)
            + list(&self.edges, &other.edges)
            + list(&self.face_ends, &other.face_ends)
            + list(&self.corners, &other.corners)
            + attributes.sum::<usize>()
            + weights
    }

    /// Looks first at what both share, which is faster than comparing it.
    fn is_same(&self, other: &Self) -> bool {
        fn is_same<T: PartialEq>(one: &Arc<T>, other: &Arc<T>) -> bool {
            Arc::ptr_eq(one, other) || one == other
        }
        let mut attributes = self.attributes.iter().zip(&other.attributes);
        self.attributes.len() == other.attributes.len()
            && attributes.all(|(one, other)| {
                (&one.name, one.domain) == (&other.name, other.domain)
                    && is_same(&one.values, &other.values)
            })
            && is_same(&self.positions, &other.positions)
            && is_same(&self.edges, &other.edges)
            && is_same(&self.face_ends, &other.face_ends)
            && is_same(&self.corners, &other.corners)
            && is_same(&self.weights, &other.weights)
            && self.materials == other.materials
            && self.drawn_uv == other.drawn_uv
    }

    /// How many elements of this kind it has.
    pub fn count(&self, domain: Domain) -> usize {
        match domain {
            Domain::Vertex => self.positions.len(),
            Domain::Edge => self.edges.len(),
            Domain::Face => self.face_ends.len(),
            Domain::Corner => self.corners.len(),
        }
    }

    pub fn positions(&self) -> &[Vec3] {
        &self.positions
    }

    pub fn positions_mut(&mut self) -> &mut [Vec3] {
        Arc::make_mut(&mut self.positions).as_mut_slice()
    }

    pub fn position(&self, vertex: u32) -> Vec3 {
        self.positions[vertex as usize]
    }

    /// The two vertices of each edge, the lowest first.
    pub fn edges(&self) -> &[[u32; 2]] {
        &self.edges
    }

    pub fn face(&self, face: u32) -> FaceCorners<'_> {
        let face = face as usize;
        let first = face
            .checked_sub(1)
            .map_or(0, |before| self.face_ends[before]);
        let corners = first as usize..self.face_ends[face] as usize;
        FaceCorners {
            first,
            corners: &self.corners[corners],
        }
    }

    pub fn faces(&self) -> impl ExactSizeIterator<Item = FaceCorners<'_>> + '_ {
        (0..self.face_ends.len() as u32).map(|face| self.face(face))
    }

    /// The vertex of a corner.
    pub fn corner_vertex(&self, corner: u32) -> u32 {
        self.corners[corner as usize].vertex
    }

    /// The edge from a corner to the next one of its face.
    pub fn corner_edge(&self, corner: u32) -> u32 {
        self.corners[corner as usize].edge
    }

    /// Names of the materials that faces choose with [`names::MATERIAL`].
    pub fn materials(&self) -> &[String] {
        &self.materials
    }

    pub fn set_materials(&mut self, materials: Vec<String>) {
        self.materials = materials;
    }

    pub fn weights(&self) -> &Weights {
        &self.weights
    }

    /// `weights` has one item for each vertex, or none at all.
    pub fn set_weights(&mut self, weights: Weights) -> Result<(), EditMeshError> {
        if !weights.vertices.is_empty() {
            self.check_count("weights", Domain::Vertex, weights.vertices.len())?;
        }
        self.weights = Arc::new(weights);
        Ok(())
    }

    fn check_count(&self, name: &str, domain: Domain, count: usize) -> Result<(), EditMeshError> {
        let expected = self.count(domain);
        match count == expected {
            true => Ok(()),
            false => Err(EditMeshError::WrongCount {
                name: name.to_owned(),
                domain,
                count,
                expected,
            }),
        }
    }
}

/// Attributes.
impl EditMesh {
    /// In the order they were added.
    pub fn attributes(&self) -> &[Attribute] {
        &self.attributes
    }

    /// `None` if there are no such values, or if they have another type.
    pub fn values<T: AttributeValue>(&self, domain: Domain, name: &str) -> Option<&[T]> {
        let mut attributes = self.attributes.iter();
        let attribute = attributes.find(|it| it.domain == domain && it.name == name)?;
        T::read(&attribute.values)
    }

    /// One value, the default one if the mesh has none.
    pub fn value<T: AttributeValue>(&self, domain: Domain, name: &str, index: u32) -> T {
        let values = self.values(domain, name);
        values.map_or(T::default(), |values| values[index as usize])
    }

    /// Adds default values if there are none, or if they have another type.
    pub fn values_mut<T: AttributeValue>(&mut self, domain: Domain, name: &str) -> &mut [T] {
        if self.values::<T>(domain, name).is_none() {
            self.store(domain, name, vec![T::default(); self.count(domain)]);
        }
        let mut attributes = self.attributes.iter_mut();
        let attribute = attributes.find(|it| it.domain == domain && it.name == name);
        let values = attribute.and_then(|it| T::write(Arc::make_mut(&mut it.values)));
        values.expect("they were just added")
    }

    /// Replaces the values that have this name, or adds them.
    pub fn set_values<T: AttributeValue>(
        &mut self,
        domain: Domain,
        name: &str,
        values: Vec<T>,
    ) -> Result<(), EditMeshError> {
        self.check_count(name, domain, values.len())?;
        self.store(domain, name, values);
        Ok(())
    }

    pub(crate) fn store<T: AttributeValue>(&mut self, domain: Domain, name: &str, values: Vec<T>) {
        let values = Arc::new(T::store(values));
        let mut attributes = self.attributes.iter_mut();
        match attributes.find(|it| it.domain == domain && it.name == name) {
            Some(attribute) => attribute.values = values,
            None => self.attributes.push(Attribute {
                name: name.to_owned(),
                domain,
                values,
            }),
        }
    }

    /// Returns whether they were there.
    pub fn remove_values(&mut self, domain: Domain, name: &str) -> bool {
        let count = self.attributes.len();
        self.attributes
            .retain(|it| it.domain != domain || it.name != name);
        self.attributes.len() != count
    }

    /// Names of the texture coordinates: every `Vec2` of the corners.
    pub fn uv_maps(&self) -> impl Iterator<Item = &str> {
        let attributes = self.attributes.iter();
        let maps =
            attributes.filter(|it| it.domain == Domain::Corner && Vec2::read(&it.values).is_some());
        maps.map(|it| it.name.as_str())
    }

    /// The texture coordinates to draw with: those that were chosen, or the first ones.
    /// (0, 0) is the top left of the image.
    pub fn drawn_uv(&self) -> Option<&str> {
        let mut maps = self.uv_maps();
        let chosen = maps.find(|name| *name == self.drawn_uv);
        chosen.or_else(|| self.uv_maps().next())
    }

    pub fn set_drawn_uv(&mut self, name: impl Into<String>) {
        self.drawn_uv = name.into();
    }

    /// The material of a face, as a position in [`materials`](Self::materials). It is the last
    /// one if the face chose one that is not there anymore.
    pub fn face_material(&self, face: u32) -> usize {
        let chosen: i32 = self.value(Domain::Face, names::MATERIAL, face);
        let last = self.materials.len().saturating_sub(1);
        usize::try_from(chosen).unwrap_or(0).min(last)
    }
}

/// Fails if a face has less than three vertices, or one of them twice.
///
/// # Arguments
///
/// * `vertices` - How many vertices the mesh has.
/// * `faces` - The vertices around each face.
pub(crate) fn check_faces(vertices: usize, faces: &[Vec<u32>]) -> Result<(), EditMeshError> {
    let mut sorted = Vec::new();
    for (index, face) in faces.iter().enumerate() {
        check_vertices("face", index, vertices, face)?;
        sorted.clone_from(face);
        sorted.sort_unstable();
        if face.len() < 3 || sorted.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(EditMeshError::WrongFace(index));
        }
    }
    Ok(())
}

/// Fails if an edge does not have two ends.
///
/// # Arguments
///
/// * `vertices` - How many vertices the mesh has.
/// * `edges` - The ends of each edge.
pub(crate) fn check_edges(vertices: usize, edges: &[[u32; 2]]) -> Result<(), EditMeshError> {
    for (index, edge) in edges.iter().enumerate() {
        check_vertices("edge", index, vertices, edge)?;
        if edge[0] == edge[1] {
            return Err(EditMeshError::WrongEdge(index));
        }
    }
    Ok(())
}

fn check_vertices(
    element: &'static str,
    index: usize,
    count: usize,
    used: &[u32],
) -> Result<(), EditMeshError> {
    match used.iter().find(|vertex| **vertex as usize >= count) {
        Some(&vertex) => Err(EditMeshError::UnknownVertex {
            element,
            index,
            vertex,
        }),
        None => Ok(()),
    }
}
