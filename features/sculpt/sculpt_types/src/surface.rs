use crate::SculptChange;
use crate::dab::VertexShape;
use crate::marks::Marks;
use crate::pieces::{Piece, cut};
use crate::places::{Bounds, Places};
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::Vec3;
use mesh_tools_types::{Ray, in_parallel};
use std::ops::Range;
use std::sync::Arc;

/// Below this, starting threads takes longer than the work.
const WORTH_THREADS: usize = 4096;

/// The mesh that the user sculpts. Its vertices move, but its edges and its faces stay the same.
///
/// It is cut in pieces, so that finding what is under a brush and moving it takes a time that depends on the
/// size of the brush, and not on the one of the mesh.
#[derive(Clone, Debug)]
pub struct SculptSurface {
    mesh: EditMesh,
    topology: Arc<Topology>,
    /// Where each face looks.
    face_normals: Vec<Vec3>,
    /// Where the surface looks at each vertex.
    normals: Vec<Vec3>,
    pieces: Vec<Piece>,
    /// The box of each piece.
    bounds: Vec<Bounds>,
    /// `None` for those that are hidden.
    piece_of_face: Arc<[Option<u32>]>,
    seen_vertices: Marks,
    seen_faces: Marks,
    seen_pieces: Marks,
}

/// Where a ray meets the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SculptHit {
    pub face: u32,
    pub place: Vec3,
    /// Where the face looks.
    pub normal: Vec3,
    /// In lengths of the direction of the ray.
    pub distance: f32,
}

impl SculptSurface {
    /// Prepares a mesh. It is long for a large one.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn new(mesh: &EditMesh) -> Self {
        let [vertices, faces] = [Domain::Vertex, Domain::Face].map(|domain| mesh.count(domain));
        let (pieces, piece_of_face) = cut(mesh);
        let mut surface = Self {
            mesh: mesh.clone(),
            topology: Arc::new(Topology::new(mesh)),
            face_normals: in_parallel(faces, |face| mesh.face_normal(face as u32)),
            normals: Vec::new(),
            seen_vertices: Marks::new(vertices),
            seen_faces: Marks::new(faces),
            seen_pieces: Marks::new(pieces.len()),
            bounds: in_parallel(pieces.len(), |piece| pieces[piece].bounds(mesh.positions())),
            pieces,
            piece_of_face: piece_of_face.into(),
        };
        surface.normals = in_parallel(vertices, |vertex| surface.shape_normal(vertex as u32));
        surface
    }

    /// The mesh as it is now.
    pub fn mesh(&self) -> &EditMesh {
        &self.mesh
    }

    /// What is around each element.
    pub fn topology(&self) -> &Arc<Topology> {
        &self.topology
    }

    /// Where a vertex is.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn position(&self, vertex: u32) -> Vec3 {
        self.mesh.position(vertex)
    }

    /// Where the surface looks at a vertex. Zero if nothing around it has an area.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn normal(&self, vertex: u32) -> Vec3 {
        self.normals[vertex as usize]
    }

    /// Where a face looks. Zero if it has no area.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    pub fn face_normal(&self, face: u32) -> Vec3 {
        self.face_normals[face as usize]
    }

    /// The vertices at the other end of the edges of a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn neighbors(&self, vertex: u32) -> impl Iterator<Item = u32> + '_ {
        let edges = self.topology.vertex_edges(vertex).iter();
        edges.map(move |edge| {
            let [a, b] = self.mesh.edges()[*edge as usize];
            if a == vertex { b } else { a }
        })
    }

    /// The surface at a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn shape(&self, vertex: u32) -> VertexShape {
        let position = self.position(vertex);
        let around = self.around(vertex, self.mesh.positions());
        VertexShape {
            position,
            normal: self.normal(vertex),
            around: around.unwrap_or(position),
        }
    }

    /// How much each vertex is kept from being sculpted, from 0 to 1. `None` if all of them are free.
    pub fn mask(&self) -> Option<&[f32]> {
        self.mesh.values(Domain::Vertex, names::MASK)
    }

    /// Changes how much vertices are kept from being sculpted.
    ///
    /// # Arguments
    ///
    /// * `changes` - The vertices, each one with its new value.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have one of the vertices.
    pub fn set_mask(&mut self, changes: &[(u32, f32)]) {
        if changes.is_empty() {
            return;
        }
        let mask = self.mesh.values_mut::<f32>(Domain::Vertex, names::MASK);
        for (vertex, value) in changes {
            mask[*vertex as usize] = *value;
        }
    }

    /// Forgets the mask if all the vertices are free.
    pub fn tidy_mask(&mut self) {
        let mask = self.mask();
        if mask.is_some_and(|mask| mask.iter().all(|value| *value == 0.0)) {
            self.mesh.remove_values(Domain::Vertex, names::MASK);
        }
    }

    /// Where the surface looks at each vertex.
    pub(crate) fn normals(&self) -> &[Vec3] {
        &self.normals
    }

    /// The middle of the neighbors of a vertex, without the edges that have no face. On a border, only those along the
    /// border count. `None` for a corner of the border, and for what has no neighbor.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    /// * `positions` - Where each vertex is.
    pub(crate) fn around(&self, vertex: u32, positions: &[Vec3]) -> Option<Vec3> {
        let mut sums = [(Vec3::ZERO, 0); 2];
        for edge in self.topology.vertex_edges(vertex) {
            let faces = self.topology.edge_faces(*edge).count();
            let [a, b] = self.mesh.edges()[*edge as usize];
            let other = positions[if a == vertex { b } else { a } as usize];
            let (sum, count) = &mut sums[usize::from(faces == 1)];
            if faces > 0 {
                *sum += other;
                *count += 1;
            }
        }
        match sums {
            [(_, 0), (_, 0..=2)] => None,
            [(sum, count), (_, 0)] | [_, (sum, count)] => Some(sum / count as f32),
        }
    }

    /// Becomes another version of the same mesh, such as the one before a stroke. Returns what is drawn in another way.
    ///
    /// # Arguments
    ///
    /// * `mesh` - A mesh with the same faces.
    ///
    /// # Panics
    ///
    /// Panics if the mesh has fewer vertices.
    pub fn move_to(&mut self, mesh: &EditMesh) -> SculptChange {
        let places = (0..).zip(mesh.positions());
        let moves = places.filter(|(vertex, place)| self.position(*vertex) != **place);
        let moves: Vec<_> = moves.map(|(vertex, place)| (vertex, *place)).collect();
        SculptChange {
            moved: self.move_vertices(&moves),
            masked: self.take_mask(mesh),
        }
    }

    /// Takes the mask of another version of the same mesh. Returns the vertices that have another one now.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The other version.
    fn take_mask(&mut self, mesh: &EditMesh) -> Vec<u32> {
        let new = mesh.values::<f32>(Domain::Vertex, names::MASK);
        let value = |mask: Option<&[f32]>, vertex: u32| mask.map_or(0.0, |it| it[vertex as usize]);
        let old = self.mask();
        if old.is_none() && new.is_none() {
            return Vec::new();
        }
        let vertices = 0..mesh.count(Domain::Vertex) as u32;
        let changed = vertices.filter(|vertex| value(old, *vertex) != value(new, *vertex));
        let changed: Vec<_> = changed.collect();
        let values: Vec<_> = changed.iter().map(|it| (*it, value(new, *it))).collect();
        match new {
            Some(_) => self.set_mask(&values),
            None => _ = self.mesh.remove_values(Domain::Vertex, names::MASK),
        }
        changed
    }

    /// The first visible face that a ray meets, on either side. `None` if it meets none.
    ///
    /// # Arguments
    ///
    /// * `ray` - The ray.
    /// * `distances` - The distances to look at.
    pub fn hit(&self, ray: Ray, distances: Range<f32>) -> Option<SculptHit> {
        let mut nearest: Option<(f32, u32)> = None;
        for (piece, bounds) in self.pieces.iter().zip(&self.bounds) {
            let end = nearest.map_or(distances.end, |(distance, _)| distance);
            if !bounds.is_crossed(ray, distances.start..end) {
                continue;
            }
            let hits = piece.faces.iter().filter_map(|face| {
                let distance = self.distance_to(ray, *face, distances.start..end)?;
                Some((distance, *face))
            });
            nearest = hits.min_by(|a, b| a.0.total_cmp(&b.0)).or(nearest);
        }
        nearest.map(|(distance, face)| SculptHit {
            face,
            place: ray.origin + ray.direction * distance,
            normal: self.face_normal(face),
            distance,
        })
    }

    /// How far a ray meets a face. `None` if it does not.
    ///
    /// # Arguments
    ///
    /// * `ray` - The ray.
    /// * `face` - The face.
    /// * `distances` - The distances to look at.
    fn distance_to(&self, ray: Ray, face: u32, distances: Range<f32>) -> Option<f32> {
        let corners = self.mesh.face(face).vertices();
        let points: Vec<_> = corners.map(|vertex| self.position(vertex)).collect();
        let triangles = self.mesh.face_triangles(face).into_iter();
        let hits = triangles.filter_map(|triangle| ray.distance_to(triangle.map(|it| points[it])));
        let hits = hits.filter(|distance| distances.contains(distance));
        hits.min_by(f32::total_cmp)
    }

    /// The vertices in a ball. Those that no visible face uses are left out.
    ///
    /// # Arguments
    ///
    /// * `center` - The middle of the ball.
    /// * `radius` - Its radius.
    pub fn within(&self, center: Vec3, radius: f32) -> Vec<u32> {
        self.places().within(center, radius)
    }

    /// The closest vertex to a point. `None` if there is none that close.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    /// * `radius` - How far to look.
    pub fn nearest(&self, point: Vec3, radius: f32) -> Option<u32> {
        let distance = |vertex: &u32| self.position(*vertex).distance_squared(point);
        let vertices = self.within(point, radius).into_iter();
        vertices.min_by(|a, b| distance(a).total_cmp(&distance(b)).then(a.cmp(b)))
    }

    /// The vertices around a line without an end. Those that no visible face uses are left out.
    ///
    /// # Arguments
    ///
    /// * `line` - A point of the line, then its direction, with a length of 1.
    /// * `radius` - How far from the line to look.
    pub fn along_line(&self, line: [Vec3; 2], radius: f32) -> Vec<u32> {
        self.places().along_line(line, radius)
    }

    /// The lowest and the highest corner of a box around the visible faces.
    pub(crate) fn limits(&self) -> [Vec3; 2] {
        Bounds::around(self.bounds.iter().flat_map(Bounds::corners)).corners()
    }

    /// Where the vertices are now.
    pub(crate) fn places(&self) -> Places<'_> {
        Places {
            pieces: &self.pieces,
            bounds: &self.bounds,
            positions: self.mesh.positions(),
        }
    }

    /// Moves vertices. Returns those that are drawn in another way: the ones that moved and those
    /// around, without those that no face uses.
    ///
    /// # Arguments
    ///
    /// * `moves` - The vertices, each one with its new place.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have one of the vertices.
    pub fn move_vertices(&mut self, moves: &[(u32, Vec3)]) -> Vec<u32> {
        let positions = self.mesh.positions_mut();
        for (vertex, position) in moves {
            positions[*vertex as usize] = *position;
        }
        let topology = self.topology.clone();
        let moved = moves.iter().map(|(vertex, _)| *vertex);
        let faces = moved.flat_map(|vertex| topology.vertex_faces(vertex));
        let faces = self.seen_faces.once(faces);
        let normals = compute(&faces, |face| self.mesh.face_normal(face));
        for (face, normal) in faces.iter().zip(normals) {
            self.face_normals[*face as usize] = normal;
        }
        let pieces = faces
            .iter()
            .filter_map(|face| self.piece_of_face[*face as usize]);
        for piece in self.seen_pieces.once(pieces) {
            let piece = piece as usize;
            self.bounds[piece] = self.pieces[piece].bounds(self.mesh.positions());
        }
        let around = faces
            .iter()
            .flat_map(|face| self.mesh.face(*face).vertices());
        let around = self.seen_vertices.once(around);
        let normals = compute(&around, |vertex| self.shape_normal(vertex));
        for (vertex, normal) in around.iter().zip(normals) {
            self.normals[*vertex as usize] = normal;
        }
        around
    }

    /// Where the surface looks at a vertex, from the faces around it.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    fn shape_normal(&self, vertex: u32) -> Vec3 {
        let corners = self.topology.vertex_corners(vertex).iter().copied();
        self.corners_normal(corners).normalize_or_zero()
    }

    /// Where the surface looks for some corners around the same vertex: each face counts as much as its angle. It
    /// does not have a length of 1.
    ///
    /// # Arguments
    ///
    /// * `corners` - The corners.
    pub(crate) fn corners_normal(&self, corners: impl Iterator<Item = u32>) -> Vec3 {
        let normals = corners.map(|corner| {
            let normal = self.face_normal(self.topology.corner_face(corner));
            normal * self.mesh.corner_angle(&self.topology, corner)
        });
        normals.sum()
    }
}

/// Computes something for each item of a list, several at once if there are many.
///
/// # Arguments
///
/// * `items` - The items.
/// * `value` - Gives the value of an item.
pub(crate) fn compute<I: Copy + Sync, T: Send>(
    items: &[I],
    value: impl Fn(I) -> T + Sync,
) -> Vec<T> {
    match items.len() < WORTH_THREADS {
        true => items.iter().map(|item| value(*item)).collect(),
        false => in_parallel(items.len(), |index| value(items[index])),
    }
}
