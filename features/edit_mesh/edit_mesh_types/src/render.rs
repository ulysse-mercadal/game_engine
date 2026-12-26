use crate::paint::drawn_color;
use crate::polygon::along_diagonal;
use crate::{Domain, EditMesh, Topology, names, newell_normal, triangulate};
use glam::{Vec2, Vec3};
use scene_types::{Mesh, Vertex};
use std::collections::{BTreeMap, HashMap};

/// What is drawn with one material.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshPart {
    /// Position in [`EditMesh::materials`].
    pub material: usize,
    pub mesh: Mesh,
    /// The vertex of the [`EditMesh`] that each vertex comes from, to find its weights.
    pub vertices: Vec<u32>,
    /// The face that each triangle comes from.
    pub faces: Vec<u32>,
    /// A corner of a face for each vertex, that is drawn there. Only for a mesh
    /// [that is about to move](EditMesh::parts_to_move).
    pub corners: Vec<u32>,
}

/// What a vertex that is drawn comes from: a vertex of the mesh, with its smooth part and its corner if they keep it apart.
type Source = (u32, Option<[u32; 2]>);

#[derive(Default)]
struct PartBuilder {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    sources: Vec<u32>,
    faces: Vec<u32>,
    corners: Vec<u32>,
    known: HashMap<(Source, [u32; 6]), u32>,
}

impl EditMesh {
    /// The direction that a face looks to. Zero for a face without a surface.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this face.
    pub fn face_normal(&self, face: u32) -> Vec3 {
        self.face_area_normal(face).normalize_or_zero()
    }

    /// The direction that a face looks to, times twice its area.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    pub fn face_area_normal(&self, face: u32) -> Vec3 {
        let corners = self.face(face);
        newell_normal(corners.vertices().map(|vertex| self.position(vertex)))
    }

    /// The middle of the corners of a face.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this face.
    pub fn face_center(&self, face: u32) -> Vec3 {
        let corners = self.face(face);
        let sum: Vec3 = corners.vertices().map(|it| self.position(it)).sum();
        sum / corners.len() as f32
    }

    /// Cuts a face in triangles, that turn like it does. Each one has three positions among the
    /// corners of the face.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this face.
    pub fn face_triangles(&self, face: u32) -> Vec<[usize; 3]> {
        let polygon = self.face(face);
        let points = polygon.vertices().map(|it| self.position(it));
        let points: Vec<_> = points.collect();
        let chosen = self.chosen_diagonal(face).zip(points[..].try_into().ok());
        let chosen = chosen.and_then(|(is_first, points)| along_diagonal(points, is_first));
        chosen.map_or_else(|| triangulate(&points), Vec::from)
    }

    /// Whether the diagonal that the user chose for a face goes through its first corner. `None` if
    /// they chose none.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    fn chosen_diagonal(&self, face: u32) -> Option<bool> {
        let marks = self.values::<bool>(Domain::Corner, names::DIAGONAL)?;
        let corners = self.face(face).indices();
        match marks[corners.start as usize..corners.end as usize] {
            [true, false, true, false] => Some(true),
            [false, true, false, true] => Some(false),
            _ => None,
        }
    }

    /// The triangles to draw, one part for each material that has faces.
    pub fn parts(&self) -> Vec<MeshPart> {
        self.parts_of(|_| true)
    }

    /// The same for some of the faces only. The light goes over them as if the others were there.
    ///
    /// # Arguments
    ///
    /// * `is_drawn` - Tells whether to take each face.
    pub fn parts_of(&self, is_drawn: impl Fn(u32) -> bool) -> Vec<MeshPart> {
        let normals = self.corner_normals(&Topology::new(self));
        self.parts_with(is_drawn, &normals, None)
    }

    /// The same for a mesh whose vertices are about to move. The faces that light does not go over share no
    /// vertex, even if they look the same way for now, and the directions that were chosen are left out.
    /// Meshes with the same faces have the same vertices in the same order, if both or none have a color at each corner.
    /// They count as already moved, so the renderer makes no lighter version of them.
    ///
    /// # Arguments
    ///
    /// * `is_drawn` - Tells whether to take each face.
    pub fn parts_to_move(&self, is_drawn: impl Fn(u32) -> bool) -> Vec<MeshPart> {
        let topology = Topology::new(self);
        let (smooth, normals) = self.shape(&topology);
        let mut parts = self.parts_with(is_drawn, &normals, Some(&smooth));
        for part in &mut parts {
            part.mesh.move_vertices([]);
        }
        parts
    }

    /// The triangles to draw of some of the faces.
    ///
    /// # Arguments
    ///
    /// * `is_drawn` - Tells whether to take each face.
    /// * `normals` - The direction that light sees at each corner.
    /// * `smooth` - The smooth part of each corner, if those of different ones share no vertex. Those that can get a color of
    ///   their own then share none either.
    fn parts_with(
        &self,
        is_drawn: impl Fn(u32) -> bool,
        normals: &[Vec3],
        smooth: Option<&[u32]>,
    ) -> Vec<MeshPart> {
        let uvs = self.drawn_uv();
        let uvs = uvs.and_then(|name| self.values::<Vec2>(Domain::Corner, name));
        let paint = self.paint();
        let is_apart = smooth.is_some() && paint.is_some_and(|paint| paint.is_by_corner());
        let mut parts: BTreeMap<usize, PartBuilder> = BTreeMap::new();
        for (index, corners) in self.faces().enumerate() {
            let face = index as u32;
            if !is_drawn(face) {
                continue;
            }
            let part = parts.entry(self.face_material(face)).or_default();
            let vertices: Vec<_> = corners.vertices().collect();
            let drawn = corners.indices().map(|corner| {
                let corner = corner as usize;
                let vertex = vertices[corner - corners.indices().start as usize];
                let color = paint.map(|paint| paint.at(corner as u32, vertex));
                let own = if is_apart { corner as u32 } else { u32::MAX };
                let source = (vertex, smooth.map(|smooth| [smooth[corner], own]));
                let drawn = Vertex {
                    position: self.position(vertex).to_array(),
                    normal: normals[corner].to_array(),
                    uv: uvs.map_or(Vec2::ZERO, |uvs| uvs[corner]).to_array(),
                    color: color.map_or(Vertex::WHITE, drawn_color),
                };
                let index = part.vertex(source, drawn);
                if smooth.is_some() && index as usize == part.corners.len() {
                    part.corners.push(corner as u32);
                }
                index
            });
            let drawn: Vec<_> = drawn.collect();
            for triangle in self.face_triangles(face) {
                part.indices.extend(triangle.map(|corner| drawn[corner]));
                part.faces.push(face);
            }
        }
        let parts = parts.into_iter();
        parts
            .map(|(material, part)| part.finish(material))
            .collect()
    }

    /// Both sides of an edge, at each of its ends. The two faces go along the edge in
    /// opposite ways, unless one is turned over.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    /// * `one` - The corner that starts the first side.
    /// * `other` - The corner that starts the other side.
    pub(crate) fn facing_corners(
        &self,
        topology: &Topology,
        [one, other]: [u32; 2],
    ) -> [[u32; 2]; 2] {
        let next = [topology.next(one), topology.next(other)];
        match self.corner_vertex(one) == self.corner_vertex(other) {
            true => [[one, other], next],
            false => [[one, next[1]], [next[0], other]],
        }
    }
}

impl PartBuilder {
    /// Adds a vertex to draw and returns its number. The same one is used by all the
    /// faces that see it the same way, or by all those of its smooth part.
    ///
    /// # Arguments
    ///
    /// * `source` - What it comes from.
    /// * `vertex` - The vertex.
    fn vertex(&mut self, source: Source, vertex: Vertex) -> u32 {
        let look = match source.1 {
            Some(_) => [0.0; 3],
            None => vertex.normal,
        };
        let [x, y, z] = look.map(f32::to_bits);
        let [u, v] = vertex.uv.map(f32::to_bits);
        let look = [x, y, z, u, v, u32::from_le_bytes(vertex.color)];
        let next = self.vertices.len() as u32;
        let index = *self.known.entry((source, look)).or_insert(next);
        if index == next {
            self.sources.push(source.0);
            self.vertices.push(vertex);
        }
        index
    }

    /// The part that was made.
    ///
    /// # Arguments
    ///
    /// * `material` - The position of its material in the mesh.
    fn finish(self, material: usize) -> MeshPart {
        let mesh = Mesh::new(self.vertices, self.indices);
        MeshPart {
            material,
            mesh: mesh.expect("triangles use the vertices that were added"),
            vertices: self.sources,
            faces: self.faces,
            corners: self.corners,
        }
    }
}
