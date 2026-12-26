use crate::surface::DetailSurface;
use edit_mesh_types::{Domain, EditMesh, Mix, names};
use glam::Vec2;
use std::collections::HashMap;

/// Two corners closer than this in the image are at the same place, as the square of a part of the image.
const SAME_UV: f32 = 1e-9;

/// The two parts of a line make a corner if they are not as opposite as this, as the cosine of their angle.
const STRAIGHT: f32 = -0.85;

/// What keeps a vertex where it is while the edges around it are merged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    /// Nothing does.
    Free,
    /// It is on a line that has to stay: a border of the surface, one between two kinds of faces, or a cut in the image.
    Line,
    /// Such lines meet, end or turn there, or it holds something else.
    Point,
}

impl DetailSurface {
    /// Whether an edge is a line that has to stay.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    /// * `sides` - The triangles on both sides of it.
    pub(crate) fn is_line(&self, ends: [u32; 2], sides: &[u32]) -> bool {
        let [one, other] = *sides else {
            return true;
        };
        let kind = |side: u32| self.face(side).map(|face| self.kinds[face as usize]);
        kind(one) != kind(other)
            || self.marks.has(ends)
            || ends
                .iter()
                .any(|end| self.uv_gap([one, other], *end) > SAME_UV)
    }

    /// How far from each other two triangles are in the image at a vertex that both have, as a square. The image where they
    /// are the farthest counts.
    ///
    /// # Arguments
    ///
    /// * `triangles` - The triangles.
    /// * `vertex` - The vertex.
    pub(crate) fn uv_gap(&self, triangles: [u32; 2], vertex: u32) -> f32 {
        let from = triangles.map(|triangle| self.corner_from(triangle, vertex));
        let [Some(one), Some(other)] = from else {
            return 0.0;
        };
        let maps = self.base.uv_maps();
        let maps = maps.filter_map(|name| self.base.values::<Vec2>(Domain::Corner, name));
        let gaps = maps.map(|map| {
            let [one, other] = [one, other].map(|from| from.sum(|corner| map[corner]));
            one.distance_squared(other)
        });
        gaps.fold(0.0, f32::max)
    }

    /// The corners of the mesh that a corner of a triangle is made from. `None` if it does not have the vertex.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    /// * `vertex` - The vertex of the corner.
    pub(crate) fn corner_from(&self, triangle: u32, vertex: u32) -> Option<&Mix> {
        let triangle = self.triangles[triangle as usize].as_ref()?;
        let place = triangle.vertices.iter().position(|it| *it == vertex)?;
        Some(&triangle.from[place])
    }

    /// What keeps a vertex where it is.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub(crate) fn hold(&self, vertex: u32) -> Hold {
        if self.is_held(vertex) {
            return Hold::Point;
        }
        let neighbors = self.neighbors(vertex).into_iter();
        let lines = neighbors.filter(|other| {
            let ends = [vertex, *other];
            self.is_line(ends, &self.along(ends))
        });
        let place = self.place(vertex);
        let ways = lines.map(|other| (self.place(other) - place).normalize_or_zero());
        match ways.collect::<Vec<_>>()[..] {
            [] => Hold::Free,
            [one, other] if one.dot(other) < STRAIGHT => Hold::Line,
            _ => Hold::Point,
        }
    }

    /// Whether an edge stays where it is: a border, or a line between two parts that have to stay apart.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    ///
    /// # Panics
    ///
    /// Panics if there is no such vertex.
    pub fn is_kept(&self, ends: [u32; 2]) -> bool {
        self.is_line(ends, &self.along(ends))
    }

    /// The vertices that an edge links to one.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    ///
    /// # Panics
    ///
    /// Panics if there is no such vertex.
    pub fn neighbors(&self, vertex: u32) -> Vec<u32> {
        let around = self.around(vertex).iter();
        let all = around.filter_map(|triangle| self.vertices(*triangle));
        let mut all: Vec<_> = all.flatten().filter(|other| *other != vertex).collect();
        all.sort_unstable();
        all.dedup();
        all
    }
}

/// A number for each face of a mesh, the same for those with the same group, the same material and the same shading,
/// all hidden or all visible.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub(crate) fn kinds_of_faces(mesh: &EditMesh) -> Vec<u32> {
    let mut known = HashMap::new();
    let kinds = (0..mesh.count(Domain::Face) as u32).map(|face| {
        let flag = |name| mesh.value::<bool>(Domain::Face, name, face);
        let kind = (
            mesh.value::<i32>(Domain::Face, names::GROUP, face),
            mesh.value::<i32>(Domain::Face, names::MATERIAL, face),
            flag(names::SMOOTH),
            flag(names::HIDDEN),
        );
        let next = known.len() as u32;
        *known.entry(kind).or_insert(next)
    });
    kinds.collect()
}
