use crate::DetailSurface;
use edit_mesh_types::{Domain, EditMesh, names};
use glam::{Vec2, Vec3, Vec4};

/// How a corner of a triangle is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CornerLook {
    /// Where the light sees that the surface looks, with a length of 1.
    pub normal: Vec3,
    pub uv: Vec2,
    /// The color over the material, see [`names::COLOR`].
    pub color: Vec4,
}

/// What says how the light goes over a mesh.
#[derive(Clone, Debug)]
pub(crate) struct Shading {
    /// Whether the light goes smoothly over each face. Empty if it does over none.
    smooth: Vec<bool>,
}

impl Shading {
    /// The one of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn new(mesh: &EditMesh) -> Self {
        let smooth = mesh.values::<bool>(Domain::Face, names::SMOOTH);
        Self {
            smooth: smooth.unwrap_or_default().to_vec(),
        }
    }
}

impl DetailSurface {
    /// How the corners of a triangle are drawn, in the order that it turns in. `None` if it is gone.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    pub fn look(&self, triangle: u32) -> Option<[CornerLook; 3]> {
        let own = self.triangles.get(triangle as usize)?.as_ref()?;
        let uvs = self.base.drawn_uv();
        let uvs = uvs.and_then(|name| self.base.values::<Vec2>(Domain::Corner, name));
        let paint = self.base.paint();
        let flat = self.area_normal(triangle).normalize_or_zero();
        Some([0, 1, 2].map(|corner| {
            let vertex = own.vertices[corner];
            let from = &own.from[corner];
            let normal = self.light_normal(triangle, vertex);
            let color = paint.map(|paint| paint.mixed(from, self.from(vertex)));
            CornerLook {
                normal: normal.normalize_or(flat),
                uv: uvs.map_or(Vec2::ZERO, |uvs| from.sum(|it| uvs[it])),
                color: color.unwrap_or_default(),
            }
        }))
    }

    /// Where a triangle looks, as long as twice its area. Zero if it is gone.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    pub fn area_normal(&self, triangle: u32) -> Vec3 {
        let corners = self.corners(triangle);
        corners.map_or(Vec3::ZERO, |[a, b, c]| (b - a).cross(c - a))
    }

    /// Where the light sees that the surface looks at a corner. Each triangle counts as much as its angle there.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle of the corner.
    /// * `vertex` - The vertex of the corner.
    fn light_normal(&self, triangle: u32, vertex: u32) -> Vec3 {
        if !self.is_smooth(triangle) {
            return self.area_normal(triangle);
        }
        let around = self.around(vertex);
        if !self.marks.may_reach(vertex) && around.iter().all(|other| self.is_smooth(*other)) {
            return self.normal_of(around, vertex);
        }
        let mut same = vec![triangle];
        let mut next = 0;
        while let Some(current) = same.get(next).copied() {
            next += 1;
            for other in self.beside(current, vertex) {
                if !same.contains(&other) {
                    same.push(other);
                }
            }
        }
        self.normal_of(&same, vertex)
    }

    /// The triangles that the light goes smoothly to from one, over its two edges at a vertex.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    /// * `vertex` - The vertex.
    fn beside(&self, triangle: u32, vertex: u32) -> impl Iterator<Item = u32> + '_ {
        let ends = self.vertices(triangle).into_iter().flatten();
        let edges = ends
            .filter(move |end| *end != vertex)
            .map(move |end| [vertex, end]);
        let smooth = edges.filter(|ends| !self.marks.is_sharp(*ends));
        let sides = smooth.map(|ends| self.along(ends));
        let sides = sides.filter(|sides| sides.len() == 2).flatten();
        sides.filter(|side| self.is_smooth(*side))
    }

    /// The mean of where some triangles look at a vertex, with their angles there as weights.
    ///
    /// # Arguments
    ///
    /// * `triangles` - Triangles that have the vertex.
    /// * `vertex` - The vertex.
    fn normal_of(&self, triangles: &[u32], vertex: u32) -> Vec3 {
        let place = self.place(vertex);
        let normals = triangles.iter().map(|triangle| {
            let ends = self.vertices(*triangle).into_iter().flatten();
            let mut sides = ends
                .filter(|end| *end != vertex)
                .map(|end| (self.place(end) - place).normalize_or_zero());
            let sides = sides.next().zip(sides.next());
            let angle = sides.map_or(0.0, |(one, other)| one.dot(other).clamp(-1.0, 1.0).acos());
            self.area_normal(*triangle).normalize_or_zero() * angle
        });
        normals.sum()
    }

    /// Whether the light goes smoothly over a triangle.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    fn is_smooth(&self, triangle: u32) -> bool {
        let face = self.face(triangle);
        face.is_some_and(|face| self.shading.smooth.get(face as usize) == Some(&true))
    }
}
