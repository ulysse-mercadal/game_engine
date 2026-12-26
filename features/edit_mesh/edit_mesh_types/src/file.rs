use crate::mesh::{Corner, check_edges, check_faces};
use crate::numbers::{Reader, Writer, damaged};
use crate::{Attribute, Domain, EditMesh, EditMeshError, Relief, Values, Weight, Weights};
use glam::{Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Without the dot.
pub const FILE_EXTENSION: &str = "mesh";

const MAGIC: [u8; 8] = *b"EDITMESH";
const VERSION: u32 = 2;
/// The version that knows no details over the faces, for those without any.
const FLAT_VERSION: u32 = 1;

/// The start of the file, as JSON, tells what the numbers that follow are. They are in the
/// order of the fields, four bytes each, the lowest first. Those of attributes come next, and those
/// of the details over the faces come last.
#[derive(Serialize, Deserialize)]
struct Header {
    vertices: usize,
    edges: usize,
    faces: usize,
    corners: usize,
    /// How many weights there are for all the vertices.
    weights: usize,
    groups: Vec<String>,
    materials: Vec<String>,
    drawn_uv: String,
    attributes: Vec<AttributeHeader>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    relief: Option<ReliefHeader>,
}

/// What the numbers of the details over the faces are. They come after the attributes.
#[derive(Serialize, Deserialize)]
struct ReliefHeader {
    levels: u32,
    painted: Vec<AttributeHeader>,
}

#[derive(Serialize, Deserialize)]
struct AttributeHeader {
    name: String,
    domain: Domain,
    values: Kind,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Bool,
    Int,
    Float,
    Vec2,
    Vec3,
    Vec4,
}

impl EditMesh {
    /// The content of a file with this mesh.
    pub fn to_bytes(&self) -> Vec<u8> {
        let header = serde_json::to_vec(&self.header());
        let header = header.expect("it only has texts and numbers");
        let mut bytes = MAGIC.to_vec();
        let version = match self.relief {
            Some(_) => VERSION,
            None => FLAT_VERSION,
        };
        bytes.extend(version.to_le_bytes());
        bytes.extend((header.len() as u32).to_le_bytes());
        bytes.extend(header);
        let mut numbers = Writer(bytes);
        numbers.floats(self.positions.iter().flat_map(|it| it.to_array()));
        numbers.integers(self.edges.iter().flatten().copied());
        numbers.integers(self.faces().map(|face| face.len() as u32));
        numbers.integers(self.corners.iter().map(|corner| corner.vertex));
        if self.has_weights() {
            let vertices = &self.weights.vertices;
            numbers.integers(vertices.iter().map(|weights| weights.len() as u32));
            let weights = || vertices.iter().flatten();
            numbers.integers(weights().map(|weight| weight.group));
            numbers.floats(weights().map(|weight| weight.value));
        }
        for attribute in &self.attributes {
            numbers.values(&attribute.values);
        }
        if let Some(relief) = &self.relief {
            for level in 1..=relief.level_count() {
                let offsets = relief.offsets(level).iter();
                numbers.floats(offsets.flat_map(|it| it.to_array()));
            }
            let painted = relief.all_painted();
            painted.for_each(|(_, _, values)| numbers.values(values));
        }
        numbers.0
    }

    /// Reads the content of a file.
    ///
    /// # Arguments
    ///
    /// * `bytes` - What [`EditMesh::to_bytes`] gave.
    ///
    /// # Errors
    ///
    /// Fails if it is not a mesh, if it comes from a newer version, or if it is damaged.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EditMeshError> {
        let rest = bytes.strip_prefix(&MAGIC).ok_or(EditMeshError::NotAMesh)?;
        let mut rest = Reader(rest);
        let version = rest.integer()?;
        if version > VERSION {
            return Err(EditMeshError::TooRecent);
        }
        let length = rest.integer()? as usize;
        let header: Header = serde_json::from_slice(rest.bytes(length)?)
            .map_err(|error| EditMeshError::Damaged(error.to_string()))?;
        header.read(rest)
    }

    fn header(&self) -> Header {
        let attributes = self.attributes.iter().map(|attribute| AttributeHeader {
            name: attribute.name.clone(),
            domain: attribute.domain,
            values: kind(&attribute.values),
        });
        Header {
            vertices: self.count(Domain::Vertex),
            edges: self.count(Domain::Edge),
            faces: self.count(Domain::Face),
            corners: self.count(Domain::Corner),
            weights: self.weights.vertices.iter().map(Vec::len).sum(),
            groups: self.weights.groups.clone(),
            materials: self.materials.clone(),
            drawn_uv: self.drawn_uv.clone(),
            attributes: attributes.collect(),
            relief: self.relief.as_ref().map(ReliefHeader::of),
        }
    }

    fn has_weights(&self) -> bool {
        self.weights.vertices.iter().any(|it| !it.is_empty())
    }
}

/// What the header says of the values of an attribute.
///
/// # Arguments
///
/// * `values` - Those of the attribute.
fn kind(values: &Values) -> Kind {
    match values {
        Values::Bool(_) => Kind::Bool,
        Values::Int(_) => Kind::Int,
        Values::Float(_) => Kind::Float,
        Values::Vec2(_) => Kind::Vec2,
        Values::Vec3(_) => Kind::Vec3,
        Values::Vec4(_) => Kind::Vec4,
    }
}

impl ReliefHeader {
    /// Describes details.
    ///
    /// # Arguments
    ///
    /// * `relief` - The details.
    fn of(relief: &Relief) -> Self {
        let painted = relief.all_painted();
        let painted = painted.map(|(name, domain, values)| AttributeHeader {
            name: name.to_owned(),
            domain,
            values: kind(values),
        });
        Self {
            levels: relief.level_count(),
            painted: painted.collect(),
        }
    }

    /// Reads the numbers that it describes.
    ///
    /// # Arguments
    ///
    /// * `numbers` - What follows the attributes.
    /// * `corners` - How many corners the mesh has.
    fn read(self, numbers: &mut Reader, corners: usize) -> Result<Relief, EditMeshError> {
        if !(1..=Relief::MOST_LEVELS).contains(&self.levels) {
            return Err(damaged("the details have a wrong number of levels"));
        }
        let mut relief = Relief::default();
        for level in 1..=self.levels {
            let offsets = numbers.vectors(corners.saturating_mul(Relief::points(level)))?;
            let offsets: Vec<_> = offsets.into_iter().map(Vec3::from_array).collect();
            if !offsets.iter().all(|offset| offset.is_finite()) {
                return Err(damaged("a detail is nowhere"));
            }
            relief.add_level(offsets);
        }
        for painted in self.painted {
            let AttributeHeader {
                name,
                domain,
                values,
            } = painted;
            let read = |count| numbers.values(values, count);
            relief.read_painted(name, domain, corners, read)?;
        }
        Ok(relief)
    }
}

impl Header {
    /// Reads the numbers that the header describes.
    ///
    /// # Arguments
    ///
    /// * `numbers` - What follows the header.
    fn read(self, mut numbers: Reader) -> Result<EditMesh, EditMeshError> {
        let positions = numbers.vectors(self.vertices)?;
        let positions: Vec<_> = positions.into_iter().map(Vec3::from_array).collect();
        if !positions.iter().all(|position| position.is_finite()) {
            let message = "a vertex is nowhere".to_owned();
            return Err(EditMeshError::Damaged(message));
        }
        let edges = numbers.integers(self.edges.saturating_mul(2))?;
        let edges: Vec<[u32; 2]> = edges.chunks_exact(2).map(|it| [it[0], it[1]]).collect();
        let sizes = numbers.integers(self.faces)?;
        let corners = numbers.integers(self.corners)?;
        let faces = split(&corners, &sizes)?;
        let mut mesh = rebuild(positions, &edges, &faces)?;
        let vertices = if self.weights > 0 {
            let sizes = numbers.integers(self.vertices)?;
            let groups = numbers.integers(self.weights)?;
            let values = numbers.floats(self.weights)?;
            let weights = groups.into_iter().zip(values);
            let weights = weights.map(|(group, value)| Weight { group, value });
            split(&weights.collect::<Vec<_>>(), &sizes)?
        } else {
            Vec::new()
        };
        mesh.weights = Arc::new(Weights::new(self.groups, vertices)?);
        for attribute in self.attributes {
            let values = numbers.values(attribute.values, mesh.count(attribute.domain))?;
            mesh.attributes.push(Attribute {
                name: attribute.name,
                domain: attribute.domain,
                values: Arc::new(values),
            });
        }
        if let Some(relief) = self.relief {
            mesh.relief = Some(relief.read(&mut numbers, mesh.count(Domain::Corner))?);
        }
        mesh.materials = self.materials;
        mesh.drawn_uv = self.drawn_uv;
        Ok(mesh)
    }
}

/// Puts a mesh back together. Edges stay in the same order, since their attributes follow it.
///
/// # Arguments
///
/// * `positions` - Where the vertices are.
/// * `edges` - The two ends of each edge.
/// * `faces` - The vertices around each face.
fn rebuild(
    positions: Vec<Vec3>,
    edges: &[[u32; 2]],
    faces: &[Vec<u32>],
) -> Result<EditMesh, EditMeshError> {
    check_faces(positions.len(), faces)?;
    let edges: Vec<_> = edges.iter().map(|[a, b]| [*a.min(b), *a.max(b)]).collect();
    let finder = EdgeFinder::new(positions.len(), &edges)?;
    let mut corners = Vec::with_capacity(faces.iter().map(Vec::len).sum());
    let mut face_ends = Vec::with_capacity(faces.len());
    for face in faces {
        let next = face.iter().cycle().skip(1);
        for (vertex, next) in face.iter().zip(next) {
            let edge = finder.find([*vertex, *next]);
            let edge = edge.ok_or_else(|| damaged("the side of a face has no edge"))?;
            let vertex = *vertex;
            corners.push(Corner { vertex, edge });
        }
        face_ends.push(corners.len() as u32);
    }
    Ok(EditMesh {
        positions: Arc::new(positions),
        edges: Arc::new(edges),
        face_ends: Arc::new(face_ends),
        corners: Arc::new(corners),
        ..EditMesh::default()
    })
}

/// Finds edges by their ends, faster than a map would.
struct EdgeFinder {
    /// Where the edges of each vertex start in `others`, then where the last ones end.
    starts: Vec<u32>,
    /// The highest vertex of each edge with the edge, by lowest vertex then in order.
    others: Vec<(u32, u32)>,
}

impl EdgeFinder {
    /// Fails if an edge is there twice, or does not have two ends.
    ///
    /// # Arguments
    ///
    /// * `vertices` - How many vertices there are.
    /// * `edges` - The ends of each edge, the lowest one first.
    fn new(vertices: usize, edges: &[[u32; 2]]) -> Result<Self, EditMeshError> {
        check_edges(vertices, edges)?;
        let mut starts = vec![0; vertices + 1];
        for [low, _] in edges {
            starts[*low as usize + 1] += 1;
        }
        for vertex in 0..vertices {
            starts[vertex + 1] += starts[vertex];
        }
        let mut next = starts.clone();
        let mut others = vec![(0, 0); edges.len()];
        for (index, [low, high]) in edges.iter().enumerate() {
            let place = &mut next[*low as usize];
            others[*place as usize] = (*high, index as u32);
            *place += 1;
        }
        for range in starts.windows(2) {
            let others = &mut others[range[0] as usize..range[1] as usize];
            others.sort_unstable();
            if let Some(twice) = others.windows(2).find(|pair| pair[0].0 == pair[1].0) {
                return Err(EditMeshError::WrongEdge(twice[1].1 as usize));
            }
        }
        Ok(Self { starts, others })
    }

    /// The edge between two vertices.
    ///
    /// # Arguments
    ///
    /// * `ends` - The vertices, in any order.
    fn find(&self, ends: [u32; 2]) -> Option<u32> {
        let [a, b] = ends;
        let low = a.min(b) as usize;
        let others = &self.others[self.starts[low] as usize..self.starts[low + 1] as usize];
        let place = others.binary_search_by_key(&a.max(b), |(other, _)| *other);
        Some(others[place.ok()?].1)
    }
}

/// Cuts a list in several, that have these lengths.
///
/// # Arguments
///
/// * `items` - The whole list.
/// * `sizes` - How long each part is. They have to use the whole list.
fn split<T: Clone>(items: &[T], sizes: &[u32]) -> Result<Vec<Vec<T>>, EditMeshError> {
    let mut rest = items;
    let lists = sizes.iter().map(|size| {
        let (list, after) = rest.split_at_checked(*size as usize)?;
        rest = after;
        Some(list.to_vec())
    });
    let lists: Option<Vec<_>> = lists.collect();
    let lists = lists.filter(|_| rest.is_empty());
    lists.ok_or_else(|| damaged("the lengths of its lists are wrong"))
}

impl Writer {
    /// Adds the values of an attribute at the end.
    ///
    /// # Arguments
    ///
    /// * `values` - One for each element.
    fn values(&mut self, values: &Values) {
        match values {
            Values::Bool(values) => self.integers(values.iter().map(|it| u32::from(*it))),
            Values::Int(values) => self.integers(values.iter().map(|it| it.cast_unsigned())),
            Values::Float(values) => self.floats(values.iter().copied()),
            Values::Vec2(values) => self.floats(values.iter().flat_map(|it| it.to_array())),
            Values::Vec3(values) => self.floats(values.iter().flat_map(|it| it.to_array())),
            Values::Vec4(values) => self.floats(values.iter().flat_map(|it| it.to_array())),
        }
    }
}

impl Reader<'_> {
    /// Takes the values of an attribute.
    ///
    /// # Arguments
    ///
    /// * `kind` - What the values are.
    /// * `count` - How many elements have one.
    fn values(&mut self, kind: Kind, count: usize) -> Result<Values, EditMeshError> {
        Ok(match kind {
            Kind::Bool => {
                let values = self.integers(count)?;
                Values::Bool(values.into_iter().map(|it| it != 0).collect())
            }
            Kind::Int => {
                let values = self.integers(count)?;
                Values::Int(values.into_iter().map(u32::cast_signed).collect())
            }
            Kind::Float => Values::Float(self.floats(count)?),
            Kind::Vec2 => {
                let values = self.vectors(count)?;
                Values::Vec2(values.into_iter().map(Vec2::from_array).collect())
            }
            Kind::Vec3 => {
                let values = self.vectors(count)?;
                Values::Vec3(values.into_iter().map(Vec3::from_array).collect())
            }
            Kind::Vec4 => {
                let values = self.vectors(count)?;
                Values::Vec4(values.into_iter().map(Vec4::from_array).collect())
            }
        })
    }
}
