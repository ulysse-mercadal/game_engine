use crate::SculptSurface;
use crate::surface::compute;
use edit_mesh_types::Domain;
use glam::Vec3;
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
    /// * `parts` - For each mesh, the [corner](edit_mesh_types::MeshPart::corners) of each vertex.
    pub fn new(surface: &SculptSurface, parts: &[&[u32]]) -> Self {
        let mesh = surface.mesh();
        let found = (0..).zip(parts).flat_map(|(part, corners)| {
            let corners = (0..).zip(*corners);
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
