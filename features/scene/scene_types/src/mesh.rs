use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::f32::consts::PI;
use std::ops::Range;
use std::sync::Arc;

/// The place of a vertex in the list of a mesh, then its new position and its new normal.
pub type VertexMove = (u32, [Vec3; 2]);

/// Triangles. Their front is where vertices turn counter-clockwise.
#[derive(Clone, Debug)]
pub struct Mesh {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    /// The lowest and highest corners of a box around the vertices.
    bounds: Option<[Vec3; 2]>,
    /// How many times its vertices changed.
    edits: u64,
    /// The last of these edits that changed each page of the vertices. Empty if there was none.
    pages: Vec<u64>,
    /// Another one for each mesh that is made or replaced whole. The copies share it.
    whole: Arc<()>,
}

/// A change of a mesh.
#[derive(Clone, Debug, PartialEq)]
pub enum MeshChange {
    /// The places of some vertices.
    Moves(Vec<VertexMove>),
    /// The [colors](Vertex::color) of some vertices.
    Colors(Vec<(u32, [u8; 4])>),
    /// All of some vertices, by their place in the list.
    Vertices(Vec<(u32, Vertex)>),
    /// All of it.
    Whole(Mesh),
}

/// How many vertices follow each other in a page. Those who follow a mesh take whole pages.
const PAGE: usize = 512;

/// How a mesh came to its vertices does not matter.
impl PartialEq for Mesh {
    fn eq(&self, other: &Self) -> bool {
        self.vertices == other.vertices && self.indices == other.indices
    }
}

engine_api::asset!(Mesh, "scene.mesh", whole);

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// Multiplies the light that the material gives back, as it is written for a screen. White leaves the material as it is.
    /// The last number does nothing.
    pub color: [u8; 4],
}

impl Vertex {
    /// The color that leaves the material as it is.
    pub const WHITE: [u8; 4] = [u8::MAX; 4];
}

impl Default for Vertex {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            normal: [0.0; 3],
            uv: [0.0; 2],
            color: Self::WHITE,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MeshError {
    #[error("a mesh is made of triangles, but has {0} indices")]
    NotTriangles(usize),
    #[error("a triangle uses the vertex {index}, there are only {count}")]
    UnknownVertex { index: u32, count: usize },
}

impl Mesh {
    /// A mesh from its triangles.
    ///
    /// # Arguments
    ///
    /// * `vertices` - The corners.
    /// * `indices` - Places in `vertices`, three for each triangle.
    ///
    /// # Errors
    ///
    /// Fails if the last triangle is not whole, or if an index is not that of a vertex.
    pub fn new(vertices: Vec<Vertex>, indices: Vec<u32>) -> Result<Self, MeshError> {
        if !indices.len().is_multiple_of(3) {
            return Err(MeshError::NotTriangles(indices.len()));
        }
        let count = vertices.len();
        match indices.iter().find(|index| **index as usize >= count) {
            Some(&index) => Err(MeshError::UnknownVertex { index, count }),
            None => Ok(Self::build(vertices, indices)),
        }
    }

    /// The corners.
    pub fn vertices(&self) -> &[Vertex] {
        &self.vertices
    }

    /// Places in the vertices, three for each triangle.
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    /// The lowest and highest corners of a box around it. `None` if it is empty.
    pub fn bounds(&self) -> Option<[Vec3; 2]> {
        self.bounds
    }

    /// Moves some of the vertices, for a mesh that is long to make again. The triangles and the texture
    /// coordinates stay the same. The [bounds](Self::bounds) grow if they have to, but never shrink.
    ///
    /// # Arguments
    ///
    /// * `moves` - What to move, and where.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have one of them.
    pub fn move_vertices(&mut self, moves: impl IntoIterator<Item = VertexMove>) {
        self.start_edit();
        for (index, [position, normal]) in moves {
            let vertex = Vertex {
                position: position.to_array(),
                normal: normal.to_array(),
                ..self.vertices[index as usize]
            };
            self.put(index, vertex);
        }
    }

    /// The same as [`move_vertices`](Self::move_vertices), for vertices that also have other texture coordinates or another color.
    ///
    /// # Arguments
    ///
    /// * `changes` - The place of each vertex in the list, with what it becomes.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have one of them.
    pub fn change_vertices(&mut self, changes: impl IntoIterator<Item = (u32, Vertex)>) {
        self.start_edit();
        for (index, vertex) in changes {
            self.put(index, vertex);
        }
    }

    /// Makes a change. Returns what changes it back, or `None` without doing anything if a vertex does not exist.
    ///
    /// # Arguments
    ///
    /// * `change` - The change.
    pub fn change(&mut self, change: MeshChange) -> Option<MeshChange> {
        match change {
            MeshChange::Moves(moves) => {
                let before = self.known(moves.iter().map(|(index, _)| *index))?;
                let before = before.into_iter().map(|(index, vertex)| {
                    let look = [vertex.position, vertex.normal].map(Vec3::from);
                    (index, look)
                });
                let before = before.collect();
                self.move_vertices(moves);
                Some(MeshChange::Moves(before))
            }
            MeshChange::Colors(colors) => {
                let before = self.known(colors.iter().map(|(index, _)| *index))?;
                let changed = before.iter().zip(colors);
                let changed = changed.map(|((index, vertex), (_, color))| {
                    let vertex = Vertex { color, ..*vertex };
                    (*index, vertex)
                });
                self.change_vertices(changed);
                let before = before.into_iter();
                let before = before.map(|(index, vertex)| (index, vertex.color));
                Some(MeshChange::Colors(before.collect()))
            }
            MeshChange::Vertices(changes) => {
                let before = self.known(changes.iter().map(|(index, _)| *index))?;
                self.change_vertices(changes);
                Some(MeshChange::Vertices(before))
            }
            MeshChange::Whole(mesh) => {
                let before = std::mem::replace(self, mesh);
                self.whole = Arc::default();
                Some(MeshChange::Whole(before))
            }
        }
    }

    /// Some vertices as they are now, or `None` if one of them does not exist.
    ///
    /// # Arguments
    ///
    /// * `indices` - Their places in the list.
    fn known(&self, indices: impl Iterator<Item = u32>) -> Option<Vec<(u32, Vertex)>> {
        let vertices = indices.map(|index| Some((index, *self.vertices.get(index as usize)?)));
        vertices.collect()
    }

    /// Starts to change the vertices.
    fn start_edit(&mut self) {
        self.edits += 1;
        self.pages.resize(self.vertices.len().div_ceil(PAGE), 0);
    }

    /// Changes a vertex, as a part of the last edit.
    ///
    /// # Arguments
    ///
    /// * `index` - Its place in the list.
    /// * `vertex` - What it becomes.
    fn put(&mut self, index: u32, vertex: Vertex) {
        let index = index as usize;
        self.vertices[index] = vertex;
        self.pages[index / PAGE] = self.edits;
        let position = Vec3::from(vertex.position);
        let [low, high] = self.bounds.unwrap_or([position, position]);
        self.bounds = Some([low.min(position), high.max(position)]);
    }

    /// How many times its vertices changed.
    pub fn edits(&self) -> u64 {
        self.edits
    }

    /// The parts of the list of vertices that changed since, the first one first.
    ///
    /// # Arguments
    ///
    /// * `edits` - How many [edits](Self::edits) are already known.
    pub fn changed_since(&self, edits: u64) -> Vec<Range<usize>> {
        let pages = self.pages.iter().enumerate();
        let changed = pages.filter(|(_, edit)| **edit > edits);
        let mut parts: Vec<Range<usize>> = Vec::new();
        for (page, _) in changed {
            let start = page * PAGE;
            let end = (start + PAGE).min(self.vertices.len());
            match parts.last_mut().filter(|part| part.end == start) {
                Some(part) => part.end = end,
                None => parts.push(start..end),
            }
        }
        parts
    }

    /// A box centered on the origin.
    ///
    /// # Arguments
    ///
    /// * `size` - Its size along each axis.
    pub fn cuboid(size: Vec3) -> Self {
        const CORNERS: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for normal in axes.into_iter().flat_map(|axis| [axis, -axis]) {
            let up = if normal.y == 0.0 { Vec3::Y } else { Vec3::Z };
            let right = up.cross(normal);
            let first = vertices.len() as u32;
            vertices.extend(CORNERS.map(|[u, v]| {
                Vertex {
                    position: ((normal + right * (2.0 * u - 1.0) + up * (1.0 - 2.0 * v)) * size
                        / 2.0)
                        .to_array(),
                    normal: normal.to_array(),
                    uv: [u, v],
                    color: Vertex::WHITE,
                }
            }));
            let triangles = [0, 1, 2, 0, 2, 3].map(|corner| first + corner);
            indices.extend(triangles);
        }
        Self::build(vertices, indices)
    }

    /// A sphere centered on the origin.
    ///
    /// # Arguments
    ///
    /// * `radius` - Its radius.
    /// * `detail` - Number of slices from pole to pole, at least 2.
    pub fn sphere(radius: f32, detail: u32) -> Self {
        let rows = detail.max(2);
        let columns = rows * 2;
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for row in 0..=rows {
            for column in 0..=columns {
                let uv = [column as f32 / columns as f32, row as f32 / rows as f32];
                let normal = on_sphere([(column % columns) as f32 / columns as f32, uv[1]]);
                vertices.push(Vertex {
                    position: (normal * radius).to_array(),
                    normal: normal.to_array(),
                    uv,
                    color: Vertex::WHITE,
                });
            }
        }
        for row in 0..rows {
            for column in 0..columns {
                let top = row * (columns + 1) + column;
                let bottom = top + columns + 1;
                let triangles = [top, bottom, top + 1, top + 1, bottom, bottom + 1];
                indices.extend(triangles);
            }
        }
        Self::build(vertices, indices)
    }

    /// Computes the bounds of a mesh whose triangles are right.
    ///
    /// # Arguments
    ///
    /// * `vertices` - The corners.
    /// * `indices` - Places in `vertices`, three for each triangle.
    fn build(vertices: Vec<Vertex>, indices: Vec<u32>) -> Self {
        let points = vertices.iter().map(|vertex| Vec3::from(vertex.position));
        let corners = points.map(|point| [point, point]);
        let bounds = corners.reduce(|[low, high], [point, _]| [low.min(point), high.max(point)]);
        Self {
            vertices,
            indices,
            bounds,
            edits: 0,
            pages: Vec::new(),
            whole: Arc::default(),
        }
    }
}

/// A point of a sphere with a radius of 1.
///
/// # Arguments
///
/// * `u` - How far around, from 0 to 1.
/// * `v` - How far from the top to the bottom, from 0 to 1.
fn on_sphere([u, v]: [f32; 2]) -> Vec3 {
    let (height, ring) = match v < 1.0 {
        true => ((v * PI).cos(), (v * PI).sin()),
        false => (-1.0, 0.0),
    };
    let angle = u * 2.0 * PI;
    Vec3::new(ring * angle.sin(), height, ring * angle.cos())
}
