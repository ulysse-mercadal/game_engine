use crate::{
    Domain, EditMesh, EditMeshError, MeshBuilder, Mix, NearPoints, Topology, Weights, names,
};
use glam::{Vec2, Vec3};
use scene_types::{Mesh, Vertex, light_of};

/// Vertices this close are at the same place, for a mesh with a size of one.
const SAME_PLACE: f32 = 1e-6;
/// Normals this close are the same.
const SAME_NORMAL: f32 = 0.9999;
/// A normal this close to the one of its face is of a flat face. The small faces of a dense ball are almost flat too.
const FLAT_NORMAL: f32 = 0.999_999;

impl EditMesh {
    /// The mesh that these triangles draw. Vertices at the same place become one, and
    /// edges are sharp where the light changed at once.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The triangles.
    pub fn from_triangles(mesh: &Mesh) -> Self {
        Self::weld(mesh).0
    }

    /// The same for a mesh whose vertices are in groups.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The triangles.
    /// * `weights` - Those of the vertices of `mesh`.
    ///
    /// # Errors
    ///
    /// If the mesh refuses the weights.
    pub fn from_weighted_triangles(mesh: &Mesh, weights: &Weights) -> Result<Self, EditMeshError> {
        let (mut result, welded) = Self::weld(mesh);
        let mut vertices = vec![None; result.count(Domain::Vertex)];
        for (vertex, place) in welded.into_iter().enumerate() {
            vertices[place as usize].get_or_insert_with(|| weights.of(vertex as u32).to_vec());
        }
        let vertices = vertices.into_iter().map(Option::unwrap_or_default);
        result.set_weights(Weights::new(weights.groups().to_vec(), vertices.collect())?)?;
        Ok(result)
    }

    /// Also gives the vertex that each one of the triangles became.
    ///
    ///
    /// Triangles with two corners at the same place, as at the poles of a sphere, are
    /// left out.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The triangles.
    fn weld(mesh: &Mesh) -> (Self, Vec<u32>) {
        let nothing = Self::default();
        let mut builder = MeshBuilder::new(&nothing);
        let size = mesh.bounds().map_or(0.0, |[low, high]| low.distance(high));
        let mut near = NearPoints::new(size * SAME_PLACE);
        let welded = mesh.vertices().iter().map(|vertex| {
            let position = Vec3::from(vertex.position);
            near.find(position).unwrap_or_else(|| {
                let vertex = builder.vertex(position, Mix::nothing());
                near.insert(position, vertex);
                vertex
            })
        });
        let welded: Vec<_> = welded.collect();
        let mut corners = Vec::with_capacity(mesh.indices().len());
        for triangle in mesh.indices().chunks_exact(3) {
            let vertices = triangle.iter().map(|index| welded[*index as usize]);
            let vertices = vertices.map(|vertex| (vertex, Mix::nothing()));
            if builder.face(vertices, Mix::nothing()).is_some() {
                corners.extend(triangle.iter().map(|index| *index as usize));
            }
        }
        let mut result = builder.finish();
        let vertices = corners.iter().map(|index| mesh.vertices()[*index]);
        let uvs: Vec<_> = vertices.clone().map(|it| Vec2::from(it.uv)).collect();
        if uvs.iter().any(|uv| *uv != Vec2::ZERO) {
            result.store(Domain::Corner, names::UV, uvs);
        }
        if vertices.clone().any(|it| it.color != Vertex::WHITE) {
            let colors = vertices.clone().map(|it| {
                let [red, green, blue, _] = it.color;
                light_of([red, green, blue]).extend(1.0)
            });
            result.store(Domain::Corner, names::COLOR, colors.collect::<Vec<_>>());
        }
        let normals: Vec<_> = vertices.map(|it| Vec3::from(it.normal)).collect();
        result.read_smoothness(&normals);
        (result, welded)
    }

    /// Finds what is smooth from the normals of the corners. An edge between flat faces
    /// is sharp by itself, so it is not marked.
    ///
    /// # Arguments
    ///
    /// * `normals` - The normal of each corner.
    fn read_smoothness(&mut self, normals: &[Vec3]) {
        let topology = Topology::new(self);
        let is_same = |a: Vec3, b: Vec3| a.dot(b) > SAME_NORMAL;
        let faces = self.faces().enumerate().map(|(face, corners)| {
            let normal = self.face_normal(face as u32);
            let mut corners = corners.indices();
            !corners.all(|corner| normals[corner as usize].dot(normal) > FLAT_NORMAL)
        });
        let smooth: Vec<_> = faces.collect();
        let sharp = (0..self.count(Domain::Edge) as u32).map(|edge| {
            let Ok(sides) = <[u32; 2]>::try_from(topology.edge_corners(edge)) else {
                return false;
            };
            let mut faces = sides.iter().map(|side| topology.corner_face(*side));
            if !faces.any(|face| smooth[face as usize]) {
                return false;
            }
            let mut ends = self.facing_corners(&topology, sides).into_iter();
            ends.any(|[a, b]| !is_same(normals[a as usize], normals[b as usize]))
        });
        let sharp: Vec<_> = sharp.collect();
        if smooth.contains(&true) {
            self.store(Domain::Face, names::SMOOTH, smooth);
        }
        if sharp.contains(&true) {
            self.store(Domain::Edge, names::SHARP, sharp);
        }
    }
}
