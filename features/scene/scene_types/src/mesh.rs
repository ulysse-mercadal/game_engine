use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::f32::consts::PI;

/// Triangles. Their front is where vertices turn counter-clockwise.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    /// The lowest and highest corners of a box around the vertices.
    bounds: Option<[Vec3; 2]>,
}

engine_api::asset!(Mesh, "scene.mesh");

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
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
                let normal = on_sphere(uv);
                vertices.push(Vertex {
                    position: (normal * radius).to_array(),
                    normal: normal.to_array(),
                    uv,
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
    let (height, ring) = ((v * PI).cos(), (v * PI).sin());
    let angle = u * 2.0 * PI;
    Vec3::new(ring * angle.sin(), height, ring * angle.cos())
}
