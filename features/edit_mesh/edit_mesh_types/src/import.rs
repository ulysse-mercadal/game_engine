use crate::{Domain, EditMesh, MeshBuilder, Mix, NearPoints, Topology, names};
use glam::{Vec2, Vec3};
use scene_types::Mesh;

/// Vertices this close are at the same place, for a mesh with a size of one.
const SAME_PLACE: f32 = 1e-6;
/// Normals this close are the same.
const SAME_NORMAL: f32 = 0.9999;

impl EditMesh {
    /// The mesh that these triangles draw. Vertices at the same place become one, and edges are
    /// sharp where the light changed at once.
    pub fn from_triangles(mesh: &Mesh) -> Self {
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
            // Those without a surface, as at the poles of a sphere, are left out.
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
        let normals: Vec<_> = vertices.map(|it| Vec3::from(it.normal)).collect();
        result.read_smoothness(&normals);
        result
    }

    /// Finds what is smooth from the normals of the corners.
    fn read_smoothness(&mut self, normals: &[Vec3]) {
        let topology = Topology::new(self);
        let is_same = |a: Vec3, b: Vec3| a.dot(b) > SAME_NORMAL;
        let faces = self.faces().enumerate().map(|(face, corners)| {
            let normal = self.face_normal(face as u32);
            let mut corners = corners.indices();
            !corners.all(|corner| is_same(normals[corner as usize], normal))
        });
        let smooth: Vec<_> = faces.collect();
        let sharp = (0..self.count(Domain::Edge) as u32).map(|edge| {
            let Ok(sides) = <[u32; 2]>::try_from(topology.edge_corners(edge)) else {
                return false;
            };
            // An edge between flat faces is sharp by itself.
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
