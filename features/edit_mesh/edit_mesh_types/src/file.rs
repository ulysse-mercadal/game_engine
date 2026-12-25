use crate::mesh::{check_edges, check_faces};
use crate::{
    Attribute, Domain, EditMesh, EditMeshError, MeshBuilder, Mix, Values, Weight, Weights,
};
use glam::{Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Without the dot.
pub const FILE_EXTENSION: &str = "mesh";

const MAGIC: [u8; 8] = *b"EDITMESH";
const VERSION: u32 = 1;

/// The start of the file, as JSON, tells what the numbers that follow are. They are in the
/// order of the fields, four bytes each, the lowest first. Those of attributes come last.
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
    pub fn to_bytes(&self) -> Vec<u8> {
        let header = serde_json::to_vec(&self.header());
        let header = header.expect("it only has texts and numbers");
        let mut bytes = MAGIC.to_vec();
        bytes.extend(VERSION.to_le_bytes());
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
        numbers.0
    }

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
        }
    }

    fn has_weights(&self) -> bool {
        self.weights.vertices.iter().any(|it| !it.is_empty())
    }
}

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

impl Header {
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
        mesh.materials = self.materials;
        mesh.drawn_uv = self.drawn_uv;
        Ok(mesh)
    }
}

/// Edges stay in the same order, since their attributes follow it.
fn rebuild(
    positions: Vec<Vec3>,
    edges: &[[u32; 2]],
    faces: &[Vec<u32>],
) -> Result<EditMesh, EditMeshError> {
    check_edges(positions.len(), edges)?;
    check_faces(positions.len(), faces)?;
    let nothing = EditMesh::default();
    let mut builder = MeshBuilder::new(&nothing);
    for position in positions {
        builder.vertex(position, Mix::nothing());
    }
    for edge in edges {
        builder.edge(*edge, Mix::nothing());
    }
    for face in faces {
        let corners = face.iter().map(|vertex| (*vertex, Mix::nothing()));
        builder.face(corners, Mix::nothing());
    }
    let mesh = builder.finish();
    match mesh.count(Domain::Edge) == edges.len() {
        true => Ok(mesh),
        false => Err(damaged("the side of a face has no edge")),
    }
}

/// Cuts a list in several, that have these lengths.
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

fn damaged(why: &str) -> EditMeshError {
    EditMeshError::Damaged(why.to_owned())
}

struct Writer(Vec<u8>);

impl Writer {
    fn integers(&mut self, values: impl Iterator<Item = u32>) {
        self.0.extend(values.flat_map(u32::to_le_bytes));
    }

    fn floats(&mut self, values: impl Iterator<Item = f32>) {
        self.0.extend(values.flat_map(f32::to_le_bytes));
    }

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

/// What is left to read. Nothing is allocated for more than what the file has.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, count: usize) -> Result<&'a [u8], EditMeshError> {
        let parts = self.0.split_at_checked(count);
        let (bytes, rest) = parts.ok_or_else(|| damaged("the end is missing"))?;
        self.0 = rest;
        Ok(bytes)
    }

    fn integer(&mut self) -> Result<u32, EditMeshError> {
        Ok(self.integers(1)?[0])
    }

    fn numbers(
        &mut self,
        count: usize,
    ) -> Result<impl Iterator<Item = [u8; 4]> + 'a, EditMeshError> {
        let bytes = self.bytes(count.saturating_mul(4))?;
        Ok(bytes.as_chunks::<4>().0.iter().copied())
    }

    fn integers(&mut self, count: usize) -> Result<Vec<u32>, EditMeshError> {
        Ok(self.numbers(count)?.map(u32::from_le_bytes).collect())
    }

    fn floats(&mut self, count: usize) -> Result<Vec<f32>, EditMeshError> {
        Ok(self.numbers(count)?.map(f32::from_le_bytes).collect())
    }

    fn vectors<const N: usize>(&mut self, count: usize) -> Result<Vec<[f32; N]>, EditMeshError> {
        let values = self.floats(count.saturating_mul(N))?;
        Ok(values.as_chunks::<N>().0.to_vec())
    }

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
