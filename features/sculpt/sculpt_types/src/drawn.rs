use crate::SculptSurface;
use crate::surface::compute;
use edit_mesh_types::{Domain, drawn_color};
use glam::{Vec3, Vec4};
use scene_types::VertexMove;

/// Finds what to change in what is drawn when the surface moves.
#[derive(Clone, Debug)]
pub struct DrawnSurface {
    /// How many meshes there are.
    parts: usize,
    /// What is drawn for each vertex, one vertex after the other.
    drawn: Vec<Drawn>,
    /// Where those of each vertex end. They start where those of the vertex before end.
    ends: Vec<u32>,
    /// The number of the smooth part of each corner, see [`smooth_parts`](edit_mesh_types::EditMesh::smooth_parts).
    smooth: Vec<u32>,
    /// What is drawn for each face. Empty for those that are hidden.
    triangles: Vec<Triangles>,
}

/// What a mesh that is drawn comes from, see [`MeshPart`](edit_mesh_types::MeshPart).
#[derive(Clone, Copy, Debug)]
pub struct DrawnSource<'a> {
    /// A corner of the surface for each vertex.
    pub corners: &'a [u32],
    /// The face of the surface for each triangle. Those of the same face follow each other.
    pub faces: &'a [u32],
}

/// The triangles of a face in a mesh that is drawn.
#[derive(Clone, Copy, Debug, Default)]
struct Triangles {
    part: u32,
    start: u32,
    count: u32,
}

/// A vertex of a mesh that is drawn.
#[derive(Clone, Copy, Debug)]
struct Drawn {
    part: u32,
    index: u32,
    /// One of the corners of the surface that it is drawn for.
    corner: u32,
}

impl DrawnSurface {
    /// Links a surface to the meshes that are drawn for it. It is long for a large one.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface, with the same faces as when these meshes were made.
    /// * `parts` - What each mesh comes from.
    pub fn new(surface: &SculptSurface, parts: &[DrawnSource]) -> Self {
        let mesh = surface.mesh();
        let found = (0..).zip(parts).flat_map(|(part, source)| {
            let corners = (0..).zip(source.corners);
            corners.map(move |(index, corner)| {
                let corner = *corner;
                let drawn = Drawn {
                    part,
                    index,
                    corner,
                };
                (mesh.corner_vertex(corner), drawn)
            })
        });
        let mut found: Vec<_> = found.collect();
        let mut ends = vec![0; mesh.count(Domain::Vertex)];
        for (vertex, _) in &found {
            ends[*vertex as usize] += 1;
        }
        let mut total = 0;
        for end in &mut ends {
            total += *end;
            *end = total;
        }
        found.sort_unstable_by_key(|(vertex, drawn)| (*vertex, drawn.part, drawn.index));
        Self {
            parts: parts.len(),
            drawn: found.into_iter().map(|(_, drawn)| drawn).collect(),
            ends,
            smooth: mesh.smooth_parts(surface.topology()),
            triangles: triangles_of(mesh.count(Domain::Face), parts),
        }
    }

    /// What to change in each mesh, in the order that they were given in.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface as it is now.
    /// * `vertices` - Those that [`move_vertices`](SculptSurface::move_vertices) gave.
    pub fn redraw(&self, surface: &SculptSurface, vertices: &[u32]) -> Vec<Vec<VertexMove>> {
        let normals = compute(vertices, |vertex| {
            let drawn = self.of(vertex).iter();
            let normals = drawn.map(|drawn| self.normal(surface, vertex, drawn.corner));
            normals.collect::<Vec<_>>()
        });
        let mut parts = vec![Vec::new(); self.parts];
        for (vertex, normals) in vertices.iter().zip(normals) {
            for (drawn, normal) in self.of(*vertex).iter().zip(normals) {
                let look = [surface.position(*vertex), normal];
                parts[drawn.part as usize].push((drawn.index, look));
            }
        }
        parts
    }

    /// What to change in the colors of each mesh, in the order that they were given in.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface as it is now.
    /// * `vertices` - Those with another color.
    pub fn recolor(&self, surface: &SculptSurface, vertices: &[u32]) -> Vec<Vec<(u32, [u8; 4])>> {
        let paint = surface.mesh().paint();
        let mut parts = vec![Vec::new(); self.parts];
        for vertex in vertices {
            for drawn in self.of(*vertex) {
                let color = paint.map_or(Vec4::ZERO, |paint| paint.at(drawn.corner, *vertex));
                parts[drawn.part as usize].push((drawn.index, drawn_color(color)));
            }
        }
        parts
    }

    /// The mask of each mesh, in the order that they were given in.
    ///
    /// # Arguments
    ///
    /// * `mask` - The value of each vertex of the surface.
    pub fn masks(&self, mask: &[f32]) -> Vec<Vec<f32>> {
        let mut masks = vec![Vec::new(); self.parts];
        for vertex in 0..self.ends.len() as u32 {
            for drawn in self.of(vertex) {
                let values: &mut Vec<f32> = &mut masks[drawn.part as usize];
                let index = drawn.index as usize;
                values.resize(values.len().max(index + 1), 0.0);
                values[index] = mask[vertex as usize];
            }
        }
        masks
    }

    /// What to change in the mask of each mesh, as each vertex that is drawn with its new value.
    ///
    /// # Arguments
    ///
    /// * `mask` - The value of each vertex of the surface.
    /// * `vertices` - Those that changed.
    pub fn redraw_mask(&self, mask: &[f32], vertices: &[u32]) -> Vec<Vec<(u32, f32)>> {
        let mut parts = vec![Vec::new(); self.parts];
        for vertex in vertices {
            for drawn in self.of(*vertex) {
                parts[drawn.part as usize].push((drawn.index, mask[*vertex as usize]));
            }
        }
        parts
    }

    /// A value for each triangle of each mesh, in the order that they were given in.
    ///
    /// # Arguments
    ///
    /// * `value` - The one of a face.
    pub fn of_faces<T: Copy + Default>(&self, value: impl Fn(u32) -> T) -> Vec<Vec<T>> {
        let mut parts = vec![Vec::new(); self.parts];
        for (face, triangles) in (0..).zip(&self.triangles) {
            let values: &mut Vec<T> = match parts.get_mut(triangles.part as usize) {
                Some(values) if triangles.count > 0 => values,
                _ => continue,
            };
            let end = (triangles.start + triangles.count) as usize;
            values.resize(values.len().max(end), T::default());
            values[triangles.start as usize..end].fill(value(face));
        }
        parts
    }

    /// What to change in the values of each mesh, as each triangle with its new value.
    ///
    /// # Arguments
    ///
    /// * `faces` - The faces that changed.
    /// * `value` - The new value of a face.
    pub fn of_changed_faces<T: Copy>(
        &self,
        faces: &[u32],
        value: impl Fn(u32) -> T,
    ) -> Vec<Vec<(u32, T)>> {
        let mut parts = vec![Vec::new(); self.parts];
        for face in faces {
            let triangles = self.triangles[*face as usize];
            let all = triangles.start..triangles.start + triangles.count;
            if !all.is_empty() {
                let value = value(*face);
                parts[triangles.part as usize].extend(all.map(|triangle| (triangle, value)));
            }
        }
        parts
    }

    /// What is drawn for a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    fn of(&self, vertex: u32) -> &[Drawn] {
        let vertex = vertex as usize;
        let start = vertex.checked_sub(1).map_or(0, |before| self.ends[before]);
        &self.drawn[start as usize..self.ends[vertex] as usize]
    }

    /// Where light sees that the surface looks at a corner.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface.
    /// * `vertex` - The vertex of the corner.
    /// * `corner` - The corner.
    fn normal(&self, surface: &SculptSurface, vertex: u32, corner: u32) -> Vec3 {
        let topology = surface.topology();
        let corners = topology.vertex_corners(vertex).iter().copied();
        let smooth = self.smooth[corner as usize];
        let corners = corners.filter(|other| self.smooth[*other as usize] == smooth);
        let face = topology.corner_face(corner);
        surface
            .corners_normal(corners)
            .normalize_or(surface.face_normal(face))
    }
}

/// Where the triangles of each face are.
///
/// # Arguments
///
/// * `count` - How many faces the surface has.
/// * `parts` - What each mesh comes from.
fn triangles_of(count: usize, parts: &[DrawnSource]) -> Vec<Triangles> {
    let mut found = vec![Triangles::default(); count];
    for (part, source) in (0..).zip(parts) {
        for (triangle, face) in (0..).zip(source.faces) {
            let triangles = &mut found[*face as usize];
            if triangles.count == 0 {
                (triangles.part, triangles.start) = (part, triangle);
            }
            triangles.count += 1;
        }
    }
    found
}
