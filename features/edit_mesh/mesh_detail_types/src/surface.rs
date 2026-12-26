use crate::Changed;
use crate::holds::kinds_of_faces;
use crate::look::Shading;
use crate::marks::Marks;
use edit_mesh_types::{Domain, EditMesh, LARGEST, Mix};
use glam::Vec3;
use std::iter::successors;
use std::sync::Arc;

/// An edge is too short below this part of the longest one that is allowed. An edge that is cut is then never merged again.
pub const SHORTEST: f32 = 0.4;

/// No edge is cut once there are as many triangles as this: a mesh cannot have more.
pub const MOST_TRIANGLES: usize = LARGEST / 3;

/// How many elements a vertex is made from at most. The others count for nearly nothing.
const MOST_PARTS: usize = 8;

/// More times than this are not needed for all the edges to have a right length.
const MOST_TIMES: usize = 24;

/// The triangles of a mesh, that can be cut and merged in a part of it. The rest of the mesh costs nothing meanwhile.
///
/// The numbers of the vertices and of the triangles never change. The vertices are first those of the mesh.
#[derive(Clone, Debug)]
pub struct DetailSurface {
    pub(crate) base: Arc<EditMesh>,
    pub(crate) places: Vec<Vec3>,
    /// The vertices of the mesh that each one is made from.
    pub(crate) from: Vec<Mix>,
    /// The triangles around each vertex. None for one that was merged in another one.
    pub(crate) around: Vec<Vec<u32>>,
    pub(crate) triangles: Vec<Option<Triangle>>,
    /// Those that are gone, whose numbers can be used again.
    pub(crate) free: Vec<u32>,
    /// Whether each face of the mesh is still as it was, but for the places of its vertices.
    pub(crate) is_whole: Vec<bool>,
    /// The kind of each face of the mesh. The line between two kinds stays where it is.
    pub(crate) kinds: Vec<u32>,
    /// Whether an edge without a face holds each vertex of the mesh.
    pub(crate) is_held: Vec<bool>,
    pub(crate) shading: Shading,
    pub(crate) marks: Marks,
}

/// A triangle of the surface.
#[derive(Clone, Debug)]
pub(crate) struct Triangle {
    pub vertices: [u32; 3],
    /// The corners of the mesh that each corner is made from.
    pub from: [Mix; 3],
    /// The face of the mesh that it is a part of.
    pub face: u32,
}

/// How large the triangles have to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detail {
    /// The longest edge.
    pub longest: f32,
    /// Whether to cut the edges that are longer.
    pub cuts: bool,
    /// Whether to merge the ends of those that are much shorter.
    pub merges: bool,
}

impl Detail {
    /// The shortest edge that is not merged.
    pub(crate) fn shortest(&self) -> f32 {
        self.longest * SHORTEST
    }
}

impl DetailSurface {
    /// The triangles of a mesh.
    ///
    /// # Arguments
    ///
    /// * `base` - The mesh.
    pub fn new(base: Arc<EditMesh>) -> Self {
        let vertices = base.count(Domain::Vertex);
        let mut surface = Self {
            places: base.positions().to_vec(),
            from: (0..vertices as u32).map(Mix::copy).collect(),
            around: vec![Vec::new(); vertices],
            triangles: Vec::with_capacity(base.count(Domain::Corner)),
            free: Vec::new(),
            is_whole: vec![true; base.count(Domain::Face)],
            kinds: kinds_of_faces(&base),
            is_held: held(&base),
            shading: Shading::new(&base),
            marks: Marks::new(&base),
            base,
        };
        for face in 0..surface.base.count(Domain::Face) as u32 {
            surface.add_face(face);
        }
        surface
    }

    /// Adds the triangles of a face of the mesh.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    fn add_face(&mut self, face: u32) {
        let base = self.base.clone();
        let polygon = base.face(face);
        let corners: Vec<_> = polygon.vertices().zip(polygon.indices()).collect();
        for triangle in base.face_triangles(face) {
            let corners = triangle.map(|corner| corners[corner]);
            self.add(Triangle {
                vertices: corners.map(|(vertex, _)| vertex),
                from: corners.map(|(_, corner)| Mix::copy(corner)),
                face,
            });
        }
    }

    /// Adds a triangle, and returns its number.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    pub(crate) fn add(&mut self, triangle: Triangle) -> u32 {
        let vertices = triangle.vertices;
        let index = match self.free.pop() {
            Some(index) => index,
            None => {
                self.triangles.push(None);
                self.triangles.len() as u32 - 1
            }
        };
        self.triangles[index as usize] = Some(triangle);
        for vertex in vertices {
            self.around[vertex as usize].push(index);
        }
        index
    }

    /// Keeps a vertex where it is, however short its edges are.
    ///
    /// # Arguments
    ///
    /// * `vertex` - A vertex of the mesh.
    ///
    /// # Panics
    ///
    /// Panics if there is no such vertex.
    pub fn hold_vertex(&mut self, vertex: u32) {
        self.is_held[vertex as usize] = true;
    }

    /// Whether [`hold_vertex`](Self::hold_vertex) or an edge without a face keeps a vertex where it is.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn is_held(&self, vertex: u32) -> bool {
        self.is_held.get(vertex as usize) == Some(&true)
    }

    /// The mesh that it comes from.
    pub fn base(&self) -> &Arc<EditMesh> {
        &self.base
    }

    /// How many vertices there are, with those that are gone.
    pub fn vertex_count(&self) -> usize {
        self.places.len()
    }

    /// How many numbers of triangles there are. Some can be free.
    pub fn count(&self) -> usize {
        self.triangles.len()
    }

    /// How many triangles there are.
    pub fn triangle_count(&self) -> usize {
        self.triangles.len() - self.free.len()
    }

    /// The vertices of a triangle, in the order that it turns in. `None` if it is gone.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    pub fn vertices(&self, triangle: u32) -> Option<[u32; 3]> {
        self.triangles
            .get(triangle as usize)?
            .as_ref()
            .map(|it| it.vertices)
    }

    /// Where the corners of a triangle are. `None` if it is gone.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    pub fn corners(&self, triangle: u32) -> Option<[Vec3; 3]> {
        Some(self.vertices(triangle)?.map(|vertex| self.place(vertex)))
    }

    /// The face of the mesh that a triangle is a part of. `None` if it is gone.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    pub fn face(&self, triangle: u32) -> Option<u32> {
        self.triangles
            .get(triangle as usize)?
            .as_ref()
            .map(|it| it.face)
    }

    /// Where a vertex is.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    ///
    /// # Panics
    ///
    /// Panics if there is no such vertex.
    pub fn place(&self, vertex: u32) -> Vec3 {
        self.places[vertex as usize]
    }

    /// Moves a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    /// * `place` - Where it goes.
    ///
    /// # Panics
    ///
    /// Panics if there is no such vertex.
    pub fn move_to(&mut self, vertex: u32, place: Vec3) {
        self.places[vertex as usize] = place;
    }

    /// The triangles around a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    ///
    /// # Panics
    ///
    /// Panics if there is no such vertex.
    pub fn around(&self, vertex: u32) -> &[u32] {
        &self.around[vertex as usize]
    }

    /// The vertices of the mesh that a vertex is made from.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    ///
    /// # Panics
    ///
    /// Panics if there is no such vertex.
    pub fn from(&self, vertex: u32) -> &Mix {
        &self.from[vertex as usize]
    }

    /// The triangles on both sides of an edge. None if there is no such edge.
    ///
    /// # Arguments
    ///
    /// * `ends` - The vertices of the edge.
    pub(crate) fn along(&self, ends: [u32; 2]) -> Vec<u32> {
        let [one, other] = ends;
        let around = self.around(one).iter().copied();
        let has_other = |it: &u32| self.vertices(*it).is_some_and(|all| all.contains(&other));
        around.filter(has_other).collect()
    }

    /// The square of the length of an edge.
    ///
    /// # Arguments
    ///
    /// * `ends` - The vertices of the edge.
    pub(crate) fn length_squared(&self, ends: [u32; 2]) -> f32 {
        let [one, other] = ends.map(|end| self.place(end));
        one.distance_squared(other)
    }

    /// Says that a triangle is not a part of a whole face anymore.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    pub(crate) fn mark(&mut self, triangle: u32) {
        if let Some(face) = self.face(triangle) {
            self.is_whole[face as usize] = false;
        }
    }

    /// Merges the edges that are too short, then cuts those that are too long.
    ///
    /// # Arguments
    ///
    /// * `triangles` - Where to look. What is made of them counts too.
    /// * `detail` - How long the edges have to be.
    /// * `is_in` - Whether to work on a triangle that is not gone, from its number.
    pub fn refine(
        &mut self,
        triangles: &[u32],
        detail: &Detail,
        is_in: impl Fn(&Self, u32) -> bool,
    ) -> Changed {
        let mut changed = Changed::default();
        if detail.longest.is_nan() || detail.longest <= 0.0 {
            return changed;
        }
        if detail.merges {
            changed.extend(self.merge_short(triangles, detail, detail.shortest(), &is_in));
        }
        if detail.cuts {
            changed.extend(self.cut_long(triangles, detail, &is_in));
        }
        changed
    }

    /// The same everywhere, until all the edges have a right length.
    ///
    /// # Arguments
    ///
    /// * `detail` - How long the edges have to be.
    /// * `is_in` - Whether to work on a triangle that is not gone, from its number.
    pub fn refine_all(&mut self, detail: &Detail, is_in: impl Fn(&Self, u32) -> bool) {
        if detail.cuts && detail.merges && detail.longest > 0.0 {
            self.refine_in_steps(detail, &is_in);
        }
        for _ in 0..MOST_TIMES {
            let all: Vec<_> = (0..self.count() as u32).collect();
            if self.refine(&all, detail, &is_in).edges == 0 {
                return;
            }
        }
    }

    /// Makes edges shorter little by little, so that thin triangles are not cut in many others that would then be merged.
    ///
    /// # Arguments
    ///
    /// * `detail` - How long the edges have to be in the end.
    /// * `is_in` - Whether to work on a triangle.
    fn refine_in_steps(&mut self, detail: &Detail, is_in: &impl Fn(&Self, u32) -> bool) {
        /// The first step, as a part of the longest edge. Between two halves of it, for a vertex that moves a little not to make
        /// an edge too long.
        const FIRST: f32 = 0.75;
        let first = self.longest() * FIRST;
        let steps = successors(Some(first), |longest| Some(longest / 2.0));
        let steps = steps.take_while(|longest| *longest > detail.longest);
        for longest in steps.take(MOST_TIMES) {
            if self.triangle_count() >= MOST_TRIANGLES {
                return;
            }
            let step = Detail { longest, ..*detail };
            let all: Vec<_> = (0..self.count() as u32).collect();
            self.cut_long(&all, &step, is_in);
            let all: Vec<_> = (0..self.count() as u32).collect();
            self.merge_short(&all, &step, detail.shortest(), is_in);
        }
    }

    /// How long the longest edge is.
    fn longest(&self) -> f32 {
        let triangles = (0..self.count() as u32).filter_map(|triangle| self.vertices(triangle));
        let edges = triangles.flat_map(|[a, b, c]| [[a, b], [b, c], [c, a]]);
        let lengths = edges.map(|ends| self.length_squared(ends));
        lengths.fold(0.0, f32::max).sqrt()
    }
}

/// Whether an edge without a face holds each vertex of a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn held(mesh: &EditMesh) -> Vec<bool> {
    let mut is_held = vec![false; mesh.count(Domain::Vertex)];
    let edges = mesh.edges().iter().zip(loose_edges(mesh));
    for (ends, _) in edges.filter(|(_, is_loose)| *is_loose) {
        ends.iter().for_each(|end| is_held[*end as usize] = true);
    }
    is_held
}

/// Whether each edge of a mesh has no face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub(crate) fn loose_edges(mesh: &EditMesh) -> Vec<bool> {
    let mut is_loose = vec![true; mesh.count(Domain::Edge)];
    for face in mesh.faces() {
        face.edges()
            .for_each(|edge| is_loose[edge as usize] = false);
    }
    is_loose
}

/// What is in the middle of two others.
///
/// # Arguments
///
/// * `one` - What the first one is made from.
/// * `other` - What the second one is made from.
pub(crate) fn middle(one: &Mix, other: &Mix) -> Mix {
    let mut parts: Vec<(u32, f32)> = Vec::new();
    for (index, weight) in one.parts().chain(other.parts()) {
        match parts.iter_mut().find(|(known, _)| *known == index) {
            Some((_, sum)) => *sum += weight,
            None => parts.push((index, weight)),
        }
    }
    parts.sort_by(|a, b| b.1.total_cmp(&a.1));
    parts.truncate(MOST_PARTS);
    match parts[..] {
        [(index, _)] => Mix::copy(index),
        _ => Mix::weighted(parts),
    }
}
