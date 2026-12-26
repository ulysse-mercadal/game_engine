use crate::SculptChange;
use crate::around::{is_on_border, middle_along_groups, middle_around, other_end};
use crate::colors::color_at;
use crate::dab::VertexShape;
use crate::marks::Marks;
use crate::nearby::{nearest, nearest_in_triangle};
use crate::pieces::{Piece, cut};
use crate::places::{Bounds, Places, Zone};
use crate::sculpture::neighbors;
use edit_mesh_types::{AttributeValue, Domain, EditMesh, Topology, names};
use glam::{Vec3, Vec4};
use mesh_tools_types::{Ray, in_parallel, parts};
use std::ops::Range;
use std::sync::{Arc, OnceLock};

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
    /// The part of each vertex, once something needs it.
    parts: OnceLock<Vec<u32>>,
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
        Self::with_topology(mesh, Arc::new(Topology::new(mesh)))
    }

    /// The same, for a mesh whose elements are around each other as in one that was already prepared.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - What is around each element.
    pub fn with_topology(mesh: &EditMesh, topology: Arc<Topology>) -> Self {
        let [vertices, faces] = [Domain::Vertex, Domain::Face].map(|domain| mesh.count(domain));
        let (pieces, piece_of_face) = cut(mesh);
        let mut surface = Self {
            mesh: mesh.clone(),
            topology,
            parts: OnceLock::new(),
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
        neighbors(&self.mesh, &self.topology, vertex)
    }

    /// The vertices at the other end of the edges of a vertex that a visible face uses.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn visible_neighbors(&self, vertex: u32) -> impl Iterator<Item = u32> + '_ {
        let edges = self.topology.vertex_edges(vertex).iter();
        let visible = edges.filter(|edge| {
            let mut faces = self.topology.edge_faces(**edge);
            faces.any(|face| self.piece_of_face[face as usize].is_some())
        });
        visible.map(move |edge| other_end(&self.mesh, *edge, vertex))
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

    /// The color over the material at a vertex, see [`names::COLOR`]. The mean of its corners if they have their own.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn color(&self, vertex: u32) -> Vec4 {
        color_at(&self.mesh, &self.topology, vertex)
    }

    /// What has the color of a vertex: the vertex itself, or its corners if they have their own.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn colored(&self, vertex: u32) -> impl Iterator<Item = u32> + '_ {
        let is_by_corner = self.mesh.paint().is_some_and(|it| it.is_by_corner());
        let corners = is_by_corner.then(|| self.topology.vertex_corners(vertex));
        let own = (!is_by_corner).then_some(vertex);
        corners.into_iter().flatten().copied().chain(own)
    }

    /// The color of a vertex or of a corner.
    ///
    /// # Arguments
    ///
    /// * `element` - One of what is [`colored`](Self::colored).
    pub(crate) fn own_color(&self, element: u32) -> Vec4 {
        let paint = self.mesh.paint();
        paint.map_or(Vec4::ZERO, |paint| paint.at(element, element))
    }

    /// Changes colors. Returns the vertices that look different, where one can be several times.
    ///
    /// # Arguments
    ///
    /// * `changes` - What is [`colored`](Self::colored), with its new color.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have one of these elements.
    pub fn set_colors(&mut self, changes: &[(u32, Vec4)]) -> Vec<u32> {
        if changes.is_empty() {
            return Vec::new();
        }
        let is_by_corner = self.mesh.paint().is_some_and(|it| it.is_by_corner());
        let domain = match is_by_corner {
            true => Domain::Corner,
            false => Domain::Vertex,
        };
        let colors = self.mesh.values_mut::<Vec4>(domain, names::COLOR);
        for (element, color) in changes {
            colors[*element as usize] = *color;
        }
        let elements = changes.iter().map(|(element, _)| *element);
        let vertices = elements.map(|element| match is_by_corner {
            true => self.mesh.corner_vertex(element),
            false => element,
        });
        vertices.collect()
    }

    /// The number of the part of the mesh that has a vertex. Two parts share nothing.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn part(&self, vertex: u32) -> u32 {
        self.parts.get_or_init(|| parts(&self.mesh))[vertex as usize]
    }

    /// The group of a face, or 0 for none.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    pub fn group(&self, face: u32) -> i32 {
        self.groups().map_or(0, |groups| groups[face as usize])
    }

    /// How many edges each vertex is away from those that a condition is true for, up to a limit.
    ///
    /// # Arguments
    ///
    /// * `most` - The limit, that the vertices further away have too.
    /// * `is_there` - The condition.
    pub fn steps_to(&self, most: u32, is_there: impl Fn(u32) -> bool + Sync) -> Vec<u32> {
        let count = self.mesh.count(Domain::Vertex);
        let mut steps = in_parallel(count, |vertex| match is_there(vertex as u32) {
            true => 0,
            false => most,
        });
        let is_first = |vertex: &u32| steps[*vertex as usize] == 0;
        let mut last: Vec<_> = (0..count as u32).filter(is_first).collect();
        for step in 1..most {
            let mut new = Vec::new();
            for vertex in last.iter().flat_map(|vertex| self.neighbors(*vertex)) {
                let known = &mut steps[vertex as usize];
                if *known > step {
                    *known = step;
                    new.push(vertex);
                }
            }
            last = new;
        }
        steps
    }

    /// Whether a vertex is on the border of the mesh.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn is_on_border(&self, vertex: u32) -> bool {
        is_on_border(&self.topology, vertex)
    }

    /// The next vertices along the visible border of the mesh.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn along_border(&self, vertex: u32) -> impl Iterator<Item = u32> + '_ {
        let edges = self.topology.vertex_edges(vertex).iter();
        let border = edges.filter(|edge| {
            let mut faces = self.topology.edge_faces(**edge);
            let first = faces.next().filter(|_| faces.next().is_none());
            first.is_some_and(|face| self.piece_of_face[face as usize].is_some())
        });
        border.map(move |edge| other_end(&self.mesh, *edge, vertex))
    }

    /// Whether a vertex is between two groups.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn is_between_groups(&self, vertex: u32) -> bool {
        let mut groups = self
            .topology
            .vertex_faces(vertex)
            .map(|face| self.group(face));
        let first = groups.next();
        groups.any(|group| Some(group) != first)
    }

    /// The group of each face, or 0 for none. `None` if no face is in a group.
    pub fn groups(&self) -> Option<&[i32]> {
        self.mesh.values(Domain::Face, names::GROUP)
    }

    /// Puts faces in groups.
    ///
    /// # Arguments
    ///
    /// * `changes` - The faces, each one with its new group.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have one of the faces.
    pub fn set_groups(&mut self, changes: &[(u32, i32)]) {
        if changes.is_empty() {
            return;
        }
        let groups = self.mesh.values_mut::<i32>(Domain::Face, names::GROUP);
        for (face, group) in changes {
            groups[*face as usize] = *group;
        }
    }

    /// The middle of the neighbors of a vertex along the border between groups. `None` if the vertex is not on it, or if
    /// it is on the border of the mesh too, that keeps its shape.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn along_groups(&self, vertex: u32) -> Option<Vec3> {
        let places = self.mesh.positions();
        middle_along_groups(&self.mesh, &self.topology, self.groups()?, vertex, places)
    }

    /// Forgets the mask if all the vertices are free, the groups if no face is in one, and the colors if there are none.
    pub fn tidy(&mut self) {
        let mask = self.mask();
        if mask.is_some_and(|mask| mask.iter().all(|value| *value == 0.0)) {
            self.mesh.remove_values(Domain::Vertex, names::MASK);
        }
        let groups = self.groups();
        if groups.is_some_and(|groups| groups.iter().all(|group| *group == 0)) {
            self.mesh.remove_values(Domain::Face, names::GROUP);
        }
        for domain in [Domain::Vertex, Domain::Corner] {
            let colors = self.mesh.values::<Vec4>(domain, names::COLOR);
            if colors.is_some_and(|colors| colors.iter().all(|color| *color == Vec4::ZERO)) {
                self.mesh.remove_values(domain, names::COLOR);
            }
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
        middle_around(&self.mesh, &self.topology, vertex, positions)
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
        let colors = [Domain::Corner, Domain::Vertex];
        let colors =
            colors.map(|domain| self.take_colors(domain, mesh.values(domain, names::COLOR)));
        SculptChange {
            moved: self.move_vertices(&moves),
            colored: colors.concat(),
            masked: self.take::<f32>(
                Domain::Vertex,
                names::MASK,
                mesh.values(Domain::Vertex, names::MASK),
            ),
            grouped: self.take::<i32>(
                Domain::Face,
                names::GROUP,
                mesh.values(Domain::Face, names::GROUP),
            ),
        }
    }

    /// Takes the colors of vertices or corners. Returns the vertices that have another one now, or whose corners do.
    ///
    /// # Arguments
    ///
    /// * `domain` - What has them.
    /// * `new` - The new ones. `None` for no color.
    pub fn take_colors(&mut self, domain: Domain, new: Option<&[Vec4]>) -> Vec<u32> {
        let mut changed = self.take(domain, names::COLOR, new);
        if domain == Domain::Corner {
            let mut is_known = vec![false; self.mesh.count(Domain::Vertex)];
            changed
                .iter_mut()
                .for_each(|corner| *corner = self.mesh.corner_vertex(*corner));
            changed.retain(|vertex| !std::mem::replace(&mut is_known[*vertex as usize], true));
        }
        changed
    }

    /// Takes other values. Returns the elements that have another one now. Those without a value have the default one.
    ///
    /// # Arguments
    ///
    /// * `domain` - What has the values.
    /// * `name` - The one of the values.
    /// * `new` - The new ones, if there are some.
    fn take<T: AttributeValue + PartialEq>(
        &mut self,
        domain: Domain,
        name: &str,
        new: Option<&[T]>,
    ) -> Vec<u32> {
        let old = self.mesh.values::<T>(domain, name);
        if old.is_none() && new.is_none() {
            return Vec::new();
        }
        let value =
            |all: Option<&[T]>, index: u32| all.map_or(T::default(), |all| all[index as usize]);
        let elements = 0..self.mesh.count(domain) as u32;
        let changed = elements.filter(|index| value(old, *index) != value(new, *index));
        let changed: Vec<_> = changed.collect();
        match new {
            Some(new) => {
                let own = self.mesh.values_mut::<T>(domain, name);
                changed
                    .iter()
                    .for_each(|index| own[*index as usize] = new[*index as usize]);
            }
            None => _ = self.mesh.remove_values(domain, name),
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
        self.places().vertices(Zone::Ball { center, radius })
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

    /// The closest visible face to a point. `None` if there is none that close.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    /// * `radius` - How far to look.
    pub fn nearest_face(&self, point: Vec3, radius: f32) -> Option<u32> {
        let center = point;
        let faces = self.places().faces(Zone::Ball { center, radius });
        let positions = self.mesh.positions();
        let distances = compute(&faces, |face| {
            self.nearest_in_face(positions, point, face).distance(point)
        });
        let near = distances.into_iter().zip(faces);
        let near = near.filter(|(distance, _)| *distance <= radius);
        let nearest = near.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        nearest.map(|(_, face)| face)
    }

    /// The closest point of a face.
    ///
    /// # Arguments
    ///
    /// * `positions` - Where the vertices are.
    /// * `point` - Where to look from.
    /// * `face` - The face.
    pub(crate) fn nearest_in_face(&self, positions: &[Vec3], point: Vec3, face: u32) -> Vec3 {
        let corners = self.mesh.face(face).vertices();
        let corners: Vec<_> = corners.map(|vertex| positions[vertex as usize]).collect();
        let triangles = self.mesh.face_triangles(face).into_iter();
        let places =
            triangles.map(|triangle| nearest_in_triangle(point, triangle.map(|it| corners[it])));
        nearest(point, places).unwrap_or(Vec3::INFINITY)
    }

    /// The vertices around a line without an end. Those that no visible face uses are left out.
    ///
    /// # Arguments
    ///
    /// * `line` - A point of the line, then its direction, with a length of 1.
    /// * `radius` - How far from the line to look.
    pub fn along_line(&self, line: [Vec3; 2], radius: f32) -> Vec<u32> {
        let [point, direction] = line;
        self.places().vertices(Zone::Line {
            point,
            direction,
            radius,
        })
    }

    /// The piece of each face. `None` for those that are hidden.
    pub(crate) fn piece_of_face(&self) -> &Arc<[Option<u32>]> {
        &self.piece_of_face
    }

    /// The lowest and the highest corner of a box around the visible faces.
    pub fn limits(&self) -> [Vec3; 2] {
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
