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
}

#[derive(Default)]
struct PartBuilder {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    sources: Vec<u32>,
    faces: Vec<u32>,
    known: HashMap<(u32, [u32; 5]), u32>,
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
        let uvs = self.drawn_uv();
        let uvs = uvs.and_then(|name| self.values::<Vec2>(Domain::Corner, name));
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
                let uv = uvs.map_or(Vec2::ZERO, |uvs| uvs[corner]);
                part.vertex(vertex, self.position(vertex), normals[corner], uv)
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

    /// The direction that light sees at each corner. Faces share it where they are smooth.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    pub fn corner_normals(&self, topology: &Topology) -> Vec<Vec3> {
        let faces = 0..self.count(Domain::Face) as u32;
        let faces: Vec<_> = faces.map(|face| self.face_normal(face)).collect();
        let mut groups = Groups::new(self.count(Domain::Corner));
        for edge in 0..self.count(Domain::Edge) as u32 {
            if let Some(sides) = self.smooth_sides(topology, edge) {
                for [one, other] in self.facing_corners(topology, sides) {
                    groups.join(one, other);
                }
            }
        }
        let mut sums = vec![Vec3::ZERO; self.count(Domain::Corner)];
        for corner in 0..sums.len() as u32 {
            let normal = faces[topology.corner_face(corner) as usize];
            let amount = self.corner_angle(topology, corner);
            sums[groups.find(corner) as usize] += normal * amount;
        }
        let normals = (0..sums.len() as u32).map(|corner| {
            let normal = sums[groups.find(corner) as usize];
            normal.normalize_or(faces[topology.corner_face(corner) as usize])
        });
        normals.collect()
    }

    /// The corners that start both sides of an edge, or `None` if light does not go
    /// smoothly over it or if it does not have two sides.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    /// * `edge` - The edge.
    fn smooth_sides(&self, topology: &Topology, edge: u32) -> Option<[u32; 2]> {
        let sides: [u32; 2] = topology.edge_corners(edge).try_into().ok()?;
        let is_sharp: bool = self.value(Domain::Edge, names::SHARP, edge);
        let mut faces = sides.iter().map(|corner| topology.corner_face(*corner));
        let are_smooth = faces.all(|face| self.value(Domain::Face, names::SMOOTH, face));
        (are_smooth && !is_sharp).then_some(sides)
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

    /// The angle between both sides of a corner, in radians. Zero if one of them has no
    /// length.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    /// * `corner` - The corner.
    fn corner_angle(&self, topology: &Topology, corner: u32) -> f32 {
        let place = |corner| self.position(self.corner_vertex(corner));
        let center = place(corner);
        let before = place(topology.previous(corner)) - center;
        let after = place(topology.next(corner)) - center;
        match before.length_squared() * after.length_squared() > 0.0 {
            true => before.angle_between(after),
            false => 0.0,
        }
    }
}

impl PartBuilder {
    /// Adds a vertex to draw and returns its number. The same one is used by all the
    /// faces that see it the same way.
    ///
    /// # Arguments
    ///
    /// * `source` - The vertex of the mesh.
    /// * `position` - Where it is.
    /// * `normal` - The direction that light sees there.
    /// * `uv` - The texture coordinates there.
    fn vertex(&mut self, source: u32, position: Vec3, normal: Vec3, uv: Vec2) -> u32 {
        let [x, y, z] = normal.to_array().map(f32::to_bits);
        let [u, v] = uv.to_array().map(f32::to_bits);
        let next = self.vertices.len() as u32;
        let index = *self.known.entry((source, [x, y, z, u, v])).or_insert(next);
        if index == next {
            self.sources.push(source);
            self.vertices.push(Vertex {
                position: position.to_array(),
                normal: normal.to_array(),
                uv: uv.to_array(),
            });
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
        }
    }
}

/// Puts items together, two by two.
struct Groups(Vec<u32>);

impl Groups {
    /// Each item starts alone in its group.
    ///
    /// # Arguments
    ///
    /// * `count` - How many items there are.
    fn new(count: usize) -> Self {
        Self((0..count as u32).collect())
    }

    /// The item that stands for the group.
    ///
    /// # Arguments
    ///
    /// * `item` - An item of the group.
    fn find(&mut self, mut item: u32) -> u32 {
        while self.0[item as usize] != item {
            let above = self.0[item as usize];
            self.0[item as usize] = self.0[above as usize];
            item = above;
        }
        item
    }

    /// Makes one group of two.
    ///
    /// # Arguments
    ///
    /// * `one` - An item of the first group.
    /// * `other` - An item of the other group.
    fn join(&mut self, one: u32, other: u32) {
        let (one, other) = (self.find(one), self.find(other));
        self.0[one.max(other) as usize] = one.min(other);
    }
}
